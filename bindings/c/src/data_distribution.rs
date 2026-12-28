//! GNSS product identity, public-distributor derivation, and exact cache IO.
//!
//! Callers own transport and product parsing. The exact-cache functions expose
//! the same cross-process lock and atomic immutable-entry protocol as the other
//! Sidereon interfaces.

use std::ffi::c_char;
use std::ptr;
use std::time::Duration;

use sidereon_core::data::{
    self as core_data, AnalysisCenter, ArchiveCompression, DataCatalogError, DistributionSource,
    ExactProductSetError, ProductCampaign, ProductDate, ProductDateTime, ProductFormat,
    ProductIdentity, ProductPublisher, ProductType, SolutionClass, Sp3ContentStartConvention,
};
use sidereon_core::exact_cache::{
    prune_exact_cache, CommittedExactCacheEntry, ExactCacheError, ExactCacheFlight,
    ExactCacheFlightRequest, ExactCacheFlightStep, ExactCacheGuard, ExactCacheOpen,
    ExactCacheOwner, ExactCachePruneAction, ExactCachePruneError, ExactCachePruneItem,
    ExactCachePruneOptions, ExactCachePruneReason, ExactCachePruneReport,
    ExactCacheSingleFlightOptions, ExactProductCache,
};

use super::{
    copy_prefix_to_c, ffi_boundary, free_boxed, init_copy_counts, parse_bounded_c_string,
    require_mut, require_out, require_ref, require_slice, set_last_error, write_boxed_handle,
    SidereonStatus,
};
use crate::engine_error::{
    engine_error_operation_boundary, engine_f64, record_engine_error, SidereonEngineErrorFamily,
};
use serde_json::Value;

pub const PRODUCT_TOKEN_C_BYTES: usize = 16;
pub const ANALYSIS_CENTER_C_BYTES: usize = 32;
pub const FORMAT_VERSION_C_BYTES: usize = 16;
pub const OFFICIAL_FILENAME_C_BYTES: usize = 160;
pub const ARCHIVE_FILENAME_C_BYTES: usize = 164;
pub const DISTRIBUTION_URL_C_BYTES: usize = 1024;

/// Standard GNSS product family.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductFamily {
    Sp3 = 0,
    Ionex = 1,
    RinexClock = 2,
    RinexNavigation = 3,
}

/// Public organization that produced or combined the product.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductPublisher {
    Igs = 0,
    Code = 1,
    Esa = 2,
    Gfz = 3,
    /// Wuhan University IGS Analysis Center (`WUM`).
    Whu = 4,
}

/// Public product solution class.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonSolutionClass {
    Final = 0,
    Rapid = 1,
    UltraRapid = 2,
    Predicted = 3,
    Broadcast = 4,
    /// Near-real-time product line, published on an hourly rhythm.
    NearRealTime = 5,
}

/// Public campaign token encoded by the official filename.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductCampaign {
    Operational = 0,
    MultiGnss = 1,
    MultiGnssExperiment = 2,
    Broadcast = 3,
}

/// Standard serialization format.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductFormat {
    Sp3 = 0,
    Ionex = 1,
    RinexClock = 2,
    RinexNavigation = 3,
}

/// Explicit public distributor or caller-provided input.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonDistributionSource {
    Direct = 0,
    NasaCddis = 1,
    LocalFile = 2,
    InMemory = 3,
}

/// Transport compression applied by a distributor.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonArchiveCompression {
    None = 0,
    Gzip = 1,
    /// Historical Unix-compress transport with a `.Z` suffix.
    ///
    /// Appended in ABI version 0.33.0; the existing numeric values are
    /// unchanged.
    UnixCompress = 2,
}

/// Cataloged relationship between an SP3 filename epoch and its first content
/// epoch.
///
/// This is archive metadata, not a value inferred from product bytes. New
/// variants may be appended in later ABI revisions.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonSp3ContentStartConvention {
    /// The first content epoch equals the epoch encoded by the filename.
    FilenameEpoch = 0,
    /// The first content epoch is exactly 24 hours before the filename epoch.
    FilenameEpochMinusOneDay = 1,
}

/// One catalog-supported product sampling token.
///
/// `token` is null-terminated. Its storage uses the same documented product-
/// token bound as identity `sample`, `span`, and `issue` fields. Retrieve an
/// exact number of these records with `sidereon_data_supported_samples`'s
/// standard caller-buffer/count contract.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonProductSample {
    pub token: [c_char; PRODUCT_TOKEN_C_BYTES],
}

/// Exact product identity, independent of distributor.
///
/// Fixed text buffers are always null-terminated. `official_filename` excludes
/// distributor transport-compression suffixes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonProductIdentity {
    /// One of SidereonProductFamily_*, encoded as uint32_t so malformed C
    /// input can be rejected without constructing an invalid Rust enum.
    pub family: u32,
    pub analysis_center: [c_char; ANALYSIS_CENTER_C_BYTES],
    /// One of SidereonProductPublisher_*.
    pub publisher: u32,
    /// One of SidereonSolutionClass_*.
    pub solution_class: u32,
    /// One of SidereonProductCampaign_*.
    pub campaign: u32,
    pub filename_version: u8,
    pub year: i32,
    pub month: u8,
    pub day: u8,
    /// Exactly 0 or 1.
    pub has_issue: u8,
    pub issue: [c_char; PRODUCT_TOKEN_C_BYTES],
    pub span: [c_char; PRODUCT_TOKEN_C_BYTES],
    pub sample: [c_char; PRODUCT_TOKEN_C_BYTES],
    pub official_filename: [c_char; OFFICIAL_FILENAME_C_BYTES],
    /// One of SidereonProductFormat_*.
    pub format: u32,
    /// Exactly 0 or 1.
    pub has_format_version: u8,
    pub format_version: [c_char; FORMAT_VERSION_C_BYTES],
    /// Exactly 0 or 1.
    pub has_prediction_horizon_days: u8,
    pub prediction_horizon_days: u8,
}

/// Public location and transport metadata for one exact product identity.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonDistributionLocation {
    pub source: SidereonDistributionSource,
    pub has_original_url: bool,
    pub original_url: [c_char; DISTRIBUTION_URL_C_BYTES],
    pub archive_filename: [c_char; ARCHIVE_FILENAME_C_BYTES],
    pub compression: SidereonArchiveCompression,
}

/// Lock-owning native exact-product cache transaction.
///
/// Release with `sidereon_exact_cache_free`; releasing it also releases the
/// cross-process entry lock.
pub struct SidereonExactCache {
    cache: ExactProductCache,
    guard: Option<ExactCacheGuard>,
}

/// Immutable digest-verified exact-product cache entry.
///
/// Byte, path, and identifier accessors copy from this handle. Release it with
/// `sidereon_exact_cache_entry_free` after the required copies are complete.
pub struct SidereonExactCacheEntry {
    entry: CommittedExactCacheEntry,
}

/// ABI version for SidereonExactCacheSingleFlightOptions.
pub const SIDEREON_EXACT_CACHE_SINGLE_FLIGHT_OPTIONS_ABI_VERSION: u32 = 1;

/// Bounded timing policy for exact-cache single-flight coordination.
///
/// Initialize with `sidereon_exact_cache_single_flight_options_init`, then
/// override durations as needed. `struct_size` and `abi_version` are checked on
/// every non-NULL use so incompatible layouts fail instead of using defaults.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonExactCacheSingleFlightOptions {
    /// Must remain the initialized `sizeof(SidereonExactCacheSingleFlightOptions)`.
    pub struct_size: u32,
    /// Must remain SIDEREON_EXACT_CACHE_SINGLE_FLIGHT_OPTIONS_ABI_VERSION.
    pub abi_version: u32,
    /// Interval between committed-entry and heartbeat observations.
    pub poll_interval_ms: u64,
    /// Interval between automatic owner heartbeat writes.
    pub heartbeat_interval_ms: u64,
    /// Continuous no-progress interval required before owner retirement.
    pub liveness_timeout_ms: u64,
    /// Maximum total time spent waiting for another owner.
    pub wait_timeout_ms: u64,
}

/// Result discriminant written by `sidereon_exact_cache_open_single_flight`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonExactCacheOpenResult {
    /// `out_entry` owns the verified committed entry; `out_owner` is NULL.
    Hit = 0,
    /// `out_owner` owns acquisition; `out_entry` is NULL.
    Owner = 1,
}

/// A single-flight open that never sleeps. Create with
/// `sidereon_exact_cache_flight_begin`, call `sidereon_exact_cache_flight_poll`
/// until it gives a hit or an owner, and release with
/// `sidereon_exact_cache_flight_free`.
pub struct SidereonExactCacheFlight {
    inner: ExactCacheFlight,
}

/// Result of one `sidereon_exact_cache_flight_poll`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonExactCacheFlightStep {
    /// `out_entry` owns a verified committed entry that the request does not
    /// refuse.
    Hit = 0,
    /// `out_owner` owns acquisition; only this caller should fetch.
    Owner = 1,
    /// Another caller owns acquisition. Poll again after `out_wait_ns`.
    Wait = 2,
    /// A step introduced by a later engine version.
    Other = 999,
}

/// ABI version for SidereonExactCachePruneOptions.
pub const SIDEREON_EXACT_CACHE_PRUNE_OPTIONS_ABI_VERSION: u32 = 1;

/// Limits and mode of `sidereon_exact_cache_prune`. Initialize with
/// `sidereon_exact_cache_prune_options_init` and set at least one limit.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonExactCachePruneOptions {
    /// Must remain the initialized `sizeof(SidereonExactCachePruneOptions)`.
    pub struct_size: u32,
    /// Must remain SIDEREON_EXACT_CACHE_PRUNE_OPTIONS_ABI_VERSION.
    pub abi_version: u32,
    /// Whether `max_age_ms` is a limit.
    pub has_max_age: bool,
    /// Retire entries committed at least this long ago.
    pub max_age_ms: u64,
    /// Whether `max_total_bytes` is a limit.
    pub has_max_total_bytes: bool,
    /// Retire entries, the oldest commit first, until the committed entries
    /// together have at most this many bytes.
    pub max_total_bytes: u64,
    /// How long the files of a retired entry stay for callers that hold only
    /// their path. With zero they are deleted at once.
    pub path_grace_ms: u64,
    /// Make the same selection and tests and change nothing.
    pub dry_run: bool,
}

/// What a prune did with one selected entry, or would do in a dry run.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonExactCachePruneAction {
    /// No longer committed: new opens miss. The files stay for the path grace.
    Retired = 0,
    /// The files are deleted.
    Removed = 1,
    /// Another process holds the entry lock.
    SkippedLocked = 2,
    /// A single-flight owner is fetching this product.
    SkippedInFlight = 3,
    /// Another entry was committed after the selection.
    SkippedChanged = 4,
    /// A filesystem operation failed; the detail text names it. The commit of
    /// the entry is unchanged.
    Failed = 5,
    /// An action introduced by a later engine version.
    Other = 999,
}

/// Why a prune selected an entry.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonExactCachePruneReason {
    /// Older than the maximum age.
    Age = 0,
    /// Needed to get to the maximum total size.
    TotalSize = 1,
    /// Not committed: replaced by a later commit, or left by a process that
    /// died during publication.
    Abandoned = 2,
    /// A reason introduced by a later engine version.
    Other = 999,
}

/// Text of a prune report entry, passed as uint32_t.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonExactCachePruneText {
    /// Path relative to the cache root, with `/` separators.
    RelativePath = 0,
    /// Code of the distribution source. Items only.
    Source = 1,
    /// Error of a failed operation, or why a path is left alone.
    Detail = 2,
}

/// Counts of one prune. In a dry run every number is what the same prune would
/// give.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonExactCachePruneSummary {
    /// Whether nothing was changed.
    pub dry_run: bool,
    /// Committed entries found.
    pub entries_seen: u64,
    /// Bytes of the committed entries before the prune.
    pub bytes_before: u64,
    /// Bytes of the committed entries after the prune.
    pub bytes_after: u64,
    /// Bytes of the entries this prune retired, removed ones included.
    pub bytes_retired: u64,
    /// Bytes this prune deleted from disk.
    pub bytes_removed: u64,
    /// Bytes above the maximum total size that remain because entries were
    /// skipped or failed.
    pub bytes_over_limit: u64,
    /// Bytes on disk after the prune in entries that are not committed.
    pub bytes_uncommitted: u64,
    /// Selected entries, read with `sidereon_exact_cache_prune_report_item`.
    pub item_count: usize,
    /// Paths outside the cache layout, read with
    /// `sidereon_exact_cache_prune_report_untouched_text`.
    pub untouched_count: usize,
}

/// One entry a prune selected. Its texts are read with
/// `sidereon_exact_cache_prune_report_item_text`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SidereonExactCachePruneItem {
    /// Bytes of the entry's files.
    pub bytes: u64,
    /// Whether the commit time is known; false for an entry that is not
    /// committed.
    pub has_committed_at: bool,
    /// Whole seconds of the commit time since 1970-01-01 UTC, rounded down.
    pub committed_at_unix_seconds: i64,
    /// Nanoseconds after `committed_at_unix_seconds`.
    pub committed_at_nanoseconds: u32,
    /// SidereonExactCachePruneReason code.
    pub reason: u32,
    /// SidereonExactCachePruneAction code.
    pub action: u32,
    /// Whether the item has a detail text.
    pub has_detail: bool,
}

/// Result of one prune. Release with `sidereon_exact_cache_prune_report_free`.
pub struct SidereonExactCachePruneReport {
    inner: ExactCachePruneReport,
}

/// Exclusive right to fetch and publish one single-flight cache miss.
///
/// Release with `sidereon_exact_cache_owner_free`. Releasing an unpublished
/// owner abandons the attempt and best-effort removes its in-flight marker.
pub struct SidereonExactCacheOwner {
    owner: Option<ExactCacheOwner>,
}

/// Byte/path component of an immutable exact-cache entry.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonExactCacheComponent {
    Product = 0,
    Archive = 1,
    Provenance = 2,
}

fn catalog_node(kind: &str, fields: Value) -> Value {
    serde_json::json!({
        "kind": kind,
        "fields": fields,
    })
}

fn cache_node(kind: &str, fields: Value) -> Value {
    serde_json::json!({
        "kind": kind,
        "fields": fields,
    })
}

pub(crate) fn product_identity_value(identity: &ProductIdentity) -> Value {
    serde_json::json!({
        "family": identity.family.code(),
        "analysis_center": identity.analysis_center.code(),
        "publisher": identity.publisher.code(),
        "solution": identity.solution.code(),
        "solution_class": identity.solution.code(),
        "campaign": identity.campaign.code(),
        "version": identity.version,
        "filename_version": identity.version,
        "date": format!(
            "{:04}-{:02}-{:02}",
            identity.date.year, identity.date.month, identity.date.day
        ),
        "year": identity.date.year,
        "month": identity.date.month,
        "day": identity.date.day,
        "issue": identity.issue,
        "span": identity.span,
        "sample": identity.sample,
        "official_filename": identity.official_filename,
        "format": identity.format.code(),
        "format_version": identity.format_version,
        "prediction_horizon_days": identity.prediction_horizon_days,
    })
}

pub(crate) fn data_catalog_error_value(error: &DataCatalogError) -> Value {
    match error {
        DataCatalogError::InvalidCelestrakGpSelector { selector, value } => catalog_node(
            "invalid_celestrak_gp_selector",
            serde_json::json!({"selector": selector, "value": value}),
        ),
        DataCatalogError::EmptyCelestrakGpResponse => {
            catalog_node("empty_celestrak_gp_response", serde_json::json!({}))
        }
        DataCatalogError::CelestrakGpDataNotFound => {
            catalog_node("celestrak_gp_data_not_found", serde_json::json!({}))
        }
        DataCatalogError::CelestrakGpNotModified {
            query,
            last_successful_download,
        } => catalog_node(
            "celestrak_gp_not_modified",
            serde_json::json!({"query": query, "last_successful_download": last_successful_download}),
        ),
        DataCatalogError::CelestrakGpHtmlResponse => {
            catalog_node("celestrak_gp_html_response", serde_json::json!({}))
        }
        DataCatalogError::InvalidCelestrakGpResponse {
            reason,
            line,
            column,
        } => catalog_node(
            "invalid_celestrak_gp_response",
            serde_json::json!({"reason": reason, "line": line, "column": column}),
        ),
        DataCatalogError::UnknownCenter(center) => {
            catalog_node("unknown_center", serde_json::json!({ "center": center }))
        }
        DataCatalogError::UnknownProductType(product_type) => catalog_node(
            "unknown_product_type",
            serde_json::json!({ "product_type": product_type }),
        ),
        DataCatalogError::UnsupportedProduct {
            center,
            product_type,
        } => catalog_node(
            "unsupported_product",
            serde_json::json!({
                "center": center.code(),
                "product_type": product_type.code(),
            }),
        ),
        DataCatalogError::UnsupportedDistribution {
            source,
            product_type,
        } => catalog_node(
            "unsupported_distribution",
            serde_json::json!({
                "source": source.code(),
                "product_type": product_type.code(),
            }),
        ),
        DataCatalogError::UnsupportedProductEra {
            center,
            product_type,
            date,
        } => catalog_node(
            "unsupported_product_era",
            serde_json::json!({
                "center": center.code(),
                "product_type": product_type.code(),
                "year": date.year,
                "month": date.month,
                "day": date.day,
                "date": format!("{:04}-{:02}-{:02}", date.year, date.month, date.day),
            }),
        ),
        DataCatalogError::UnsupportedDistributionEra {
            source,
            center,
            product_type,
            date,
        } => catalog_node(
            "unsupported_distribution_era",
            serde_json::json!({
                "source": source.code(),
                "center": center.code(),
                "product_type": product_type.code(),
                "year": date.year,
                "month": date.month,
                "day": date.day,
                "date": format!("{:04}-{:02}-{:02}", date.year, date.month, date.day),
            }),
        ),
        DataCatalogError::NoDistributionSources => {
            catalog_node("no_distribution_sources", serde_json::json!({}))
        }
        DataCatalogError::InvalidOfficialFilename(filename) => catalog_node(
            "invalid_official_filename",
            serde_json::json!({ "filename": filename }),
        ),
        DataCatalogError::InconsistentProductIdentity { field } => catalog_node(
            "inconsistent_product_identity",
            serde_json::json!({ "field": field }),
        ),
        DataCatalogError::NoOpenMirror {
            center,
            product_type,
        } => catalog_node(
            "no_open_mirror",
            serde_json::json!({
                "center": center,
                "product_type": product_type,
            }),
        ),
        DataCatalogError::InvalidDate { year, month, day } => catalog_node(
            "invalid_date",
            serde_json::json!({
                "year": year,
                "month": month,
                "day": day,
            }),
        ),
        DataCatalogError::DateOutOfRange => {
            catalog_node("date_out_of_range", serde_json::json!({}))
        }
        DataCatalogError::DateBeforeGpsEpoch(date) => catalog_node(
            "date_before_gps_epoch",
            serde_json::json!({
                "year": date.year,
                "month": date.month,
                "day": date.day,
                "date": format!("{:04}-{:02}-{:02}", date.year, date.month, date.day),
            }),
        ),
        DataCatalogError::InvalidGpsDayOfWeek(day_of_week) => catalog_node(
            "invalid_gps_day_of_week",
            serde_json::json!({ "day_of_week": day_of_week }),
        ),
        DataCatalogError::InvalidSample(sample) => {
            catalog_node("invalid_sample", serde_json::json!({ "sample": sample }))
        }
        DataCatalogError::UnsupportedSample {
            center,
            product_type,
            sample,
        } => catalog_node(
            "unsupported_sample",
            serde_json::json!({
                "center": center.code(),
                "product_type": product_type.code(),
                "sample": sample,
            }),
        ),
        DataCatalogError::InvalidSpan(span) => {
            catalog_node("invalid_span", serde_json::json!({ "span": span }))
        }
        DataCatalogError::InvalidIssue(issue) => {
            catalog_node("invalid_issue", serde_json::json!({ "issue": issue }))
        }
        DataCatalogError::MissingIssue { center } => catalog_node(
            "missing_issue",
            serde_json::json!({ "center": center.code() }),
        ),
        DataCatalogError::UnexpectedIssue { center } => catalog_node(
            "unexpected_issue",
            serde_json::json!({ "center": center.code() }),
        ),
        DataCatalogError::UnsupportedIssue { center, issue } => catalog_node(
            "unsupported_issue",
            serde_json::json!({
                "center": center.code(),
                "issue": issue,
            }),
        ),
        DataCatalogError::InvalidDateTime {
            hour,
            minute,
            second,
        } => catalog_node(
            "invalid_date_time",
            serde_json::json!({
                "hour": hour,
                "minute": minute,
                "second": second,
            }),
        ),
        DataCatalogError::NoUltraIssue => catalog_node("no_ultra_issue", serde_json::json!({})),
        DataCatalogError::NoAvailableUltraIssue => {
            catalog_node("no_available_ultra_issue", serde_json::json!({}))
        }
        DataCatalogError::UnsupportedNominalSchedule {
            center,
            product_type,
        } => catalog_node(
            "unsupported_nominal_schedule",
            serde_json::json!({
                "center": center.code(),
                "product_type": product_type.code(),
            }),
        ),
        DataCatalogError::UnrecognizedArchiveListing { reason } => catalog_node(
            "unrecognized_archive_listing",
            serde_json::json!({ "reason": reason }),
        ),
        DataCatalogError::InvalidStation(station) => {
            catalog_node("invalid_station", serde_json::json!({ "station": station }))
        }
        DataCatalogError::InvalidCoordinate {
            lat_deg_bits,
            lon_deg_bits,
        } => catalog_node(
            "invalid_coordinate",
            serde_json::json!({
                "lat_deg_bits": lat_deg_bits,
                "lon_deg_bits": lon_deg_bits,
                "lat_deg": engine_f64(f64::from_bits(*lat_deg_bits)),
                "lon_deg": engine_f64(f64::from_bits(*lon_deg_bits)),
                "latitude_deg": engine_f64(f64::from_bits(*lat_deg_bits)),
                "longitude_deg": engine_f64(f64::from_bits(*lon_deg_bits)),
            }),
        ),
        DataCatalogError::InvalidTileIndex {
            lat_index,
            lon_index,
        } => catalog_node(
            "invalid_tile_index",
            serde_json::json!({
                "lat_index": lat_index,
                "lon_index": lon_index,
            }),
        ),
        DataCatalogError::InvalidTileId(tile_id) => {
            catalog_node("invalid_tile_id", serde_json::json!({ "tile_id": tile_id }))
        }
    }
}

pub(crate) fn exact_product_set_error_value(error: &ExactProductSetError) -> Value {
    match error {
        ExactProductSetError::EmptyExpected => {
            catalog_node("empty_expected", serde_json::json!({}))
        }
        ExactProductSetError::InvalidExpected { index, source } => catalog_node(
            "invalid_expected",
            serde_json::json!({
                "index": index,
                "source": data_catalog_error_value(source),
            }),
        ),
        ExactProductSetError::InvalidAvailable { index, source } => catalog_node(
            "invalid_available",
            serde_json::json!({
                "index": index,
                "source": data_catalog_error_value(source),
            }),
        ),
        ExactProductSetError::Mismatch {
            missing,
            unexpected,
            duplicate_expected,
            duplicate_available,
        } => catalog_node(
            "mismatch",
            serde_json::json!({
                "missing": missing.iter().map(product_identity_value).collect::<Vec<_>>(),
                "unexpected": unexpected.iter().map(product_identity_value).collect::<Vec<_>>(),
                "duplicate_expected": duplicate_expected.iter().map(product_identity_value).collect::<Vec<_>>(),
                "duplicate_available": duplicate_available.iter().map(product_identity_value).collect::<Vec<_>>(),
            }),
        ),
    }
}

pub(crate) fn exact_cache_error_value(error: &ExactCacheError) -> Value {
    match error {
        ExactCacheError::Identity(source) => cache_node(
            "identity",
            serde_json::json!({
                "source": data_catalog_error_value(source),
            }),
        ),
        ExactCacheError::InvalidEntryId => cache_node("invalid_entry_id", serde_json::json!({})),
        ExactCacheError::InvalidCommit(reason) => cache_node(
            "invalid_commit",
            serde_json::json!({
                "reason": reason,
            }),
        ),
        ExactCacheError::Io { operation, source } => cache_node(
            "io",
            serde_json::json!({
                "operation": operation,
                "raw_os_error": source.raw_os_error(),
                "kind": format!("{:?}", source.kind()),
                "message": source.to_string(),
            }),
        ),
        ExactCacheError::LockTimeout => cache_node("lock_timeout", serde_json::json!({})),
        ExactCacheError::SingleFlightTimeout => {
            cache_node("single_flight_timeout", serde_json::json!({}))
        }
        ExactCacheError::SingleFlightOwnershipLost => {
            cache_node("single_flight_ownership_lost", serde_json::json!({}))
        }
        ExactCacheError::InvalidSingleFlightOptions => {
            cache_node("invalid_single_flight_options", serde_json::json!({}))
        }
        ExactCacheError::UnsupportedPlatform => {
            cache_node("unsupported_platform", serde_json::json!({}))
        }
    }
}

pub(super) fn map_catalog_error(fn_name: &str, error: DataCatalogError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Catalog,
        fn_name,
        data_catalog_error_value(&error),
    );
    set_last_error(format!("{fn_name}: {error}"));
    SidereonStatus::InvalidArgument
}

fn map_exact_product_set_error(fn_name: &str, error: ExactProductSetError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Catalog,
        fn_name,
        exact_product_set_error_value(&error),
    );
    set_last_error(format!("{fn_name}: {error}"));
    SidereonStatus::InvalidArgument
}

pub(super) fn map_cache_error(fn_name: &str, error: ExactCacheError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::ExactCache,
        fn_name,
        exact_cache_error_value(&error),
    );
    let status = if matches!(
        error,
        ExactCacheError::LockTimeout | ExactCacheError::SingleFlightTimeout
    ) {
        SidereonStatus::Timeout
    } else {
        SidereonStatus::InvalidArgument
    };
    set_last_error(format!("{fn_name}: {error}"));
    status
}

pub(super) fn map_generic_error(fn_name: &str, error: impl core::fmt::Display) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {error}"));
    SidereonStatus::InvalidArgument
}

fn default_single_flight_options() -> SidereonExactCacheSingleFlightOptions {
    let defaults = ExactCacheSingleFlightOptions::default();
    SidereonExactCacheSingleFlightOptions {
        struct_size: std::mem::size_of::<SidereonExactCacheSingleFlightOptions>() as u32,
        abi_version: SIDEREON_EXACT_CACHE_SINGLE_FLIGHT_OPTIONS_ABI_VERSION,
        poll_interval_ms: defaults.poll_interval.as_millis() as u64,
        heartbeat_interval_ms: defaults.heartbeat_interval.as_millis() as u64,
        liveness_timeout_ms: defaults.liveness_timeout.as_millis() as u64,
        wait_timeout_ms: defaults.wait_timeout.as_millis() as u64,
    }
}

unsafe fn single_flight_options_from_c(
    fn_name: &str,
    options: *const SidereonExactCacheSingleFlightOptions,
) -> Result<ExactCacheSingleFlightOptions, SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(ExactCacheSingleFlightOptions::default());
    };
    let expected_size = std::mem::size_of::<SidereonExactCacheSingleFlightOptions>();
    if options.struct_size as usize != expected_size {
        set_last_error(format!(
            "{fn_name}: options struct_size must be {expected_size}"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    if options.abi_version != SIDEREON_EXACT_CACHE_SINGLE_FLIGHT_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported options abi_version {}",
            options.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut o = ExactCacheSingleFlightOptions::default();
    o.poll_interval = Duration::from_millis(options.poll_interval_ms);
    o.heartbeat_interval = Duration::from_millis(options.heartbeat_interval_ms);
    o.liveness_timeout = Duration::from_millis(options.liveness_timeout_ms);
    o.wait_timeout = Duration::from_millis(options.wait_timeout_ms);
    Ok(o)
}

pub(super) fn fixed_text<const N: usize>(
    fn_name: &str,
    label: &str,
    value: &str,
) -> Result<[c_char; N], SidereonStatus> {
    if value.as_bytes().contains(&0) || value.len() >= N {
        set_last_error(format!(
            "{fn_name}: {label} exceeds its fixed output buffer"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut output = [0; N];
    for (target, byte) in output.iter_mut().zip(value.bytes()) {
        *target = byte as c_char;
    }
    Ok(output)
}

pub(super) fn invalid_discriminant(fn_name: &str, label: &str, value: u32) -> SidereonStatus {
    set_last_error(format!(
        "{fn_name}: {label} has invalid discriminant {value}"
    ));
    SidereonStatus::InvalidArgument
}

pub(super) fn bool_from_c(fn_name: &str, label: &str, value: u8) -> Result<bool, SidereonStatus> {
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => {
            set_last_error(format!("{fn_name}: {label} must be exactly 0 or 1"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn family_from_c(fn_name: &str, label: &str, value: u32) -> Result<ProductType, SidereonStatus> {
    match value {
        value if value == SidereonProductFamily::Sp3 as u32 => Ok(ProductType::Sp3),
        value if value == SidereonProductFamily::Ionex as u32 => Ok(ProductType::Ionex),
        value if value == SidereonProductFamily::RinexClock as u32 => Ok(ProductType::Clk),
        value if value == SidereonProductFamily::RinexNavigation as u32 => Ok(ProductType::Nav),
        _ => Err(invalid_discriminant(fn_name, label, value)),
    }
}

pub(super) fn source_from_c(
    fn_name: &str,
    label: &str,
    value: u32,
) -> Result<DistributionSource, SidereonStatus> {
    match value {
        value if value == SidereonDistributionSource::Direct as u32 => {
            Ok(DistributionSource::Direct)
        }
        value if value == SidereonDistributionSource::NasaCddis as u32 => {
            Ok(DistributionSource::NasaCddis)
        }
        value if value == SidereonDistributionSource::LocalFile as u32 => {
            Ok(DistributionSource::LocalFile)
        }
        value if value == SidereonDistributionSource::InMemory as u32 => {
            Ok(DistributionSource::InMemory)
        }
        _ => Err(invalid_discriminant(fn_name, label, value)),
    }
}

pub(super) fn compression_from_c(
    fn_name: &str,
    label: &str,
    value: u32,
) -> Result<ArchiveCompression, SidereonStatus> {
    match value {
        value if value == SidereonArchiveCompression::None as u32 => Ok(ArchiveCompression::None),
        value if value == SidereonArchiveCompression::Gzip as u32 => Ok(ArchiveCompression::Gzip),
        value if value == SidereonArchiveCompression::UnixCompress as u32 => {
            Ok(ArchiveCompression::UnixCompress)
        }
        _ => Err(invalid_discriminant(fn_name, label, value)),
    }
}

fn publisher_from_c(
    fn_name: &str,
    label: &str,
    value: u32,
) -> Result<ProductPublisher, SidereonStatus> {
    match value {
        value if value == SidereonProductPublisher::Igs as u32 => Ok(ProductPublisher::Igs),
        value if value == SidereonProductPublisher::Code as u32 => Ok(ProductPublisher::Code),
        value if value == SidereonProductPublisher::Esa as u32 => Ok(ProductPublisher::Esa),
        value if value == SidereonProductPublisher::Gfz as u32 => Ok(ProductPublisher::Gfz),
        value if value == SidereonProductPublisher::Whu as u32 => Ok(ProductPublisher::Whu),
        _ => Err(invalid_discriminant(fn_name, label, value)),
    }
}

fn solution_from_c(
    fn_name: &str,
    label: &str,
    value: u32,
) -> Result<SolutionClass, SidereonStatus> {
    match value {
        value if value == SidereonSolutionClass::Final as u32 => Ok(SolutionClass::Final),
        value if value == SidereonSolutionClass::Rapid as u32 => Ok(SolutionClass::Rapid),
        value if value == SidereonSolutionClass::UltraRapid as u32 => Ok(SolutionClass::UltraRapid),
        value if value == SidereonSolutionClass::Predicted as u32 => Ok(SolutionClass::Predicted),
        value if value == SidereonSolutionClass::Broadcast as u32 => Ok(SolutionClass::Broadcast),
        value if value == SidereonSolutionClass::NearRealTime as u32 => {
            Ok(SolutionClass::NearRealTime)
        }
        _ => Err(invalid_discriminant(fn_name, label, value)),
    }
}

fn campaign_from_c(
    fn_name: &str,
    label: &str,
    value: u32,
) -> Result<ProductCampaign, SidereonStatus> {
    match value {
        value if value == SidereonProductCampaign::Operational as u32 => {
            Ok(ProductCampaign::Operational)
        }
        value if value == SidereonProductCampaign::MultiGnss as u32 => {
            Ok(ProductCampaign::MultiGnss)
        }
        value if value == SidereonProductCampaign::MultiGnssExperiment as u32 => {
            Ok(ProductCampaign::MultiGnssExperiment)
        }
        value if value == SidereonProductCampaign::Broadcast as u32 => {
            Ok(ProductCampaign::Broadcast)
        }
        _ => Err(invalid_discriminant(fn_name, label, value)),
    }
}

fn format_from_c(fn_name: &str, label: &str, value: u32) -> Result<ProductFormat, SidereonStatus> {
    match value {
        value if value == SidereonProductFormat::Sp3 as u32 => Ok(ProductFormat::Sp3),
        value if value == SidereonProductFormat::Ionex as u32 => Ok(ProductFormat::Ionex),
        value if value == SidereonProductFormat::RinexClock as u32 => Ok(ProductFormat::RinexClock),
        value if value == SidereonProductFormat::RinexNavigation as u32 => {
            Ok(ProductFormat::RinexNavigation)
        }
        _ => Err(invalid_discriminant(fn_name, label, value)),
    }
}

fn publisher_from_core(value: ProductPublisher) -> SidereonProductPublisher {
    match value {
        ProductPublisher::Igs => SidereonProductPublisher::Igs,
        ProductPublisher::Code => SidereonProductPublisher::Code,
        ProductPublisher::Esa => SidereonProductPublisher::Esa,
        ProductPublisher::Gfz => SidereonProductPublisher::Gfz,
        ProductPublisher::Whu => SidereonProductPublisher::Whu,
    }
}

fn solution_from_core(value: SolutionClass) -> SidereonSolutionClass {
    match value {
        SolutionClass::Final => SidereonSolutionClass::Final,
        SolutionClass::Rapid => SidereonSolutionClass::Rapid,
        SolutionClass::UltraRapid => SidereonSolutionClass::UltraRapid,
        SolutionClass::Predicted => SidereonSolutionClass::Predicted,
        SolutionClass::Broadcast => SidereonSolutionClass::Broadcast,
        SolutionClass::NearRealTime => SidereonSolutionClass::NearRealTime,
    }
}

fn campaign_from_core(value: ProductCampaign) -> SidereonProductCampaign {
    match value {
        ProductCampaign::Operational => SidereonProductCampaign::Operational,
        ProductCampaign::MultiGnss => SidereonProductCampaign::MultiGnss,
        ProductCampaign::MultiGnssExperiment => SidereonProductCampaign::MultiGnssExperiment,
        ProductCampaign::Broadcast => SidereonProductCampaign::Broadcast,
    }
}

fn format_from_core(value: ProductFormat) -> SidereonProductFormat {
    match value {
        ProductFormat::Sp3 => SidereonProductFormat::Sp3,
        ProductFormat::Ionex => SidereonProductFormat::Ionex,
        ProductFormat::RinexClock => SidereonProductFormat::RinexClock,
        ProductFormat::RinexNavigation => SidereonProductFormat::RinexNavigation,
    }
}

fn compression_from_core(value: ArchiveCompression) -> SidereonArchiveCompression {
    match value {
        ArchiveCompression::None => SidereonArchiveCompression::None,
        ArchiveCompression::Gzip => SidereonArchiveCompression::Gzip,
        ArchiveCompression::UnixCompress => SidereonArchiveCompression::UnixCompress,
    }
}

fn sp3_content_start_from_core(
    value: Sp3ContentStartConvention,
) -> Option<SidereonSp3ContentStartConvention> {
    match value {
        Sp3ContentStartConvention::FilenameEpoch => {
            Some(SidereonSp3ContentStartConvention::FilenameEpoch)
        }
        Sp3ContentStartConvention::FilenameEpochMinusOneDay => {
            Some(SidereonSp3ContentStartConvention::FilenameEpochMinusOneDay)
        }
        // The core enum is non-exhaustive. An interface release must add an
        // explicit C discriminant before it can expose any future convention.
        _ => None,
    }
}

pub(super) fn identity_to_c(
    fn_name: &str,
    identity: &ProductIdentity,
) -> Result<SidereonProductIdentity, SidereonStatus> {
    Ok(SidereonProductIdentity {
        family: match identity.family {
            ProductType::Sp3 => SidereonProductFamily::Sp3 as u32,
            ProductType::Ionex => SidereonProductFamily::Ionex as u32,
            ProductType::Clk => SidereonProductFamily::RinexClock as u32,
            ProductType::Nav => SidereonProductFamily::RinexNavigation as u32,
        },
        analysis_center: fixed_text(fn_name, "analysis_center", identity.analysis_center.code())?,
        publisher: publisher_from_core(identity.publisher) as u32,
        solution_class: solution_from_core(identity.solution) as u32,
        campaign: campaign_from_core(identity.campaign) as u32,
        filename_version: identity.version,
        year: identity.date.year,
        month: identity.date.month,
        day: identity.date.day,
        has_issue: u8::from(identity.issue.is_some()),
        issue: fixed_text(fn_name, "issue", identity.issue.as_deref().unwrap_or(""))?,
        span: fixed_text(fn_name, "span", &identity.span)?,
        sample: fixed_text(fn_name, "sample", &identity.sample)?,
        official_filename: fixed_text(fn_name, "official_filename", &identity.official_filename)?,
        format: format_from_core(identity.format) as u32,
        has_format_version: u8::from(identity.format_version.is_some()),
        format_version: fixed_text(
            fn_name,
            "format_version",
            identity.format_version.as_deref().unwrap_or(""),
        )?,
        has_prediction_horizon_days: u8::from(identity.prediction_horizon_days.is_some()),
        prediction_horizon_days: identity.prediction_horizon_days.unwrap_or(0),
    })
}

fn product_identity_json(identity: &ProductIdentity) -> serde_json::Value {
    serde_json::json!({
        "family": identity.family.code(),
        "analysis_center": identity.analysis_center.code(),
        "publisher": identity.publisher.code(),
        "solution_class": identity.solution.code(),
        "campaign": identity.campaign.code(),
        "filename_version": identity.version,
        "date": format!(
            "{:04}-{:02}-{:02}",
            identity.date.year, identity.date.month, identity.date.day
        ),
        "issue": identity.issue.as_deref().unwrap_or(""),
        "span": identity.span,
        "sample": identity.sample,
        "official_filename": identity.official_filename,
        "format": identity.format.code(),
        "format_version": identity.format_version,
        "prediction_horizon_days": identity.prediction_horizon_days,
    })
}

fn nominal_coverage_interval_json(
    interval: Option<core_data::NominalCoverageInterval>,
) -> serde_json::Value {
    match interval {
        Some(interval) => serde_json::json!({
            "from": interval.from.to_string(),
            "until": interval.until.to_string(),
        }),
        None => serde_json::Value::Null,
    }
}

pub(super) fn fixed_text_from_c<const N: usize>(
    fn_name: &str,
    label: &str,
    value: &[c_char; N],
) -> Result<String, SidereonStatus> {
    let end = value.iter().position(|&byte| byte == 0).ok_or_else(|| {
        set_last_error(format!("{fn_name}: {label} is not null-terminated"));
        SidereonStatus::InvalidArgument
    })?;
    let bytes = value[..end]
        .iter()
        .map(|&byte| crate::c_char_to_u8(byte))
        .collect::<Vec<_>>();
    String::from_utf8(bytes).map_err(|_| {
        set_last_error(format!("{fn_name}: {label} is not UTF-8"));
        SidereonStatus::InvalidArgument
    })
}

pub(super) fn identity_from_c(
    fn_name: &str,
    identity: &SidereonProductIdentity,
) -> Result<ProductIdentity, SidereonStatus> {
    let issue = fixed_text_from_c(fn_name, "identity.issue", &identity.issue)?;
    let has_issue = bool_from_c(fn_name, "identity.has_issue", identity.has_issue)?;
    let has_format_version = bool_from_c(
        fn_name,
        "identity.has_format_version",
        identity.has_format_version,
    )?;
    let has_prediction_horizon_days = bool_from_c(
        fn_name,
        "identity.has_prediction_horizon_days",
        identity.has_prediction_horizon_days,
    )?;
    let product = ProductIdentity {
        family: family_from_c(fn_name, "identity.family", identity.family)?,
        analysis_center: fixed_text_from_c(
            fn_name,
            "identity.analysis_center",
            &identity.analysis_center,
        )?
        .parse()
        .map_err(|error| map_catalog_error(fn_name, error))?,
        publisher: publisher_from_c(fn_name, "identity.publisher", identity.publisher)?,
        solution: solution_from_c(fn_name, "identity.solution_class", identity.solution_class)?,
        campaign: campaign_from_c(fn_name, "identity.campaign", identity.campaign)?,
        version: identity.filename_version,
        date: ProductDate::new(identity.year, identity.month, identity.day)
            .map_err(|error| map_catalog_error(fn_name, error))?,
        issue: if has_issue { Some(issue) } else { None },
        span: fixed_text_from_c(fn_name, "identity.span", &identity.span)?,
        sample: fixed_text_from_c(fn_name, "identity.sample", &identity.sample)?,
        official_filename: fixed_text_from_c(
            fn_name,
            "identity.official_filename",
            &identity.official_filename,
        )?,
        format: format_from_c(fn_name, "identity.format", identity.format)?,
        format_version: if has_format_version {
            Some(fixed_text_from_c(
                fn_name,
                "identity.format_version",
                &identity.format_version,
            )?)
        } else {
            None
        },
        prediction_horizon_days: has_prediction_horizon_days
            .then_some(identity.prediction_horizon_days),
    };
    product
        .validate()
        .map_err(|error| map_catalog_error(fn_name, error))?;
    Ok(product)
}

#[derive(Clone, Copy)]
struct ProductInputs {
    center: *const c_char,
    family: u32,
    year: i32,
    month: u8,
    day: u8,
    sample: *const c_char,
    issue: *const c_char,
}

pub(super) unsafe fn center_from_c(
    fn_name: &str,
    label: &str,
    center: *const c_char,
) -> Result<AnalysisCenter, SidereonStatus> {
    let center = parse_bounded_c_string(fn_name, label, center, ANALYSIS_CENTER_C_BYTES)?;
    AnalysisCenter::from_code(&center).ok_or_else(|| {
        set_last_error(format!("{fn_name}: unknown analysis center {center:?}"));
        SidereonStatus::InvalidArgument
    })
}

unsafe fn product_spec(
    fn_name: &str,
    input: ProductInputs,
) -> Result<core_data::ProductSpec, SidereonStatus> {
    let center = center_from_c(fn_name, "center", input.center)?;
    let date = ProductDate::new(input.year, input.month, input.day)
        .map_err(|error| map_catalog_error(fn_name, error))?;
    let sample = if input.sample.is_null() {
        None
    } else {
        Some(parse_bounded_c_string(fn_name, "sample", input.sample, 16)?)
    };
    let issue = if input.issue.is_null() {
        None
    } else {
        Some(parse_bounded_c_string(fn_name, "issue", input.issue, 16)?)
    };
    let family = family_from_c(fn_name, "family", input.family)?;
    core_data::product(center, family, date, sample.as_deref(), issue.as_deref())
        .map_err(|error| map_catalog_error(fn_name, error))
}

/// Return the next catalog issue nominally due at or after a UTC instant as a
/// JSON object.
///
/// This is a pure catalog query and performs no archive access. The object
/// contains the exact product `identity`, its UTC `due_at`, and half-open
/// `covers.observed` / `covers.predicted` UTC intervals (each nullable).
/// `family` is one SidereonProductFamily_* value encoded as uint32_t.
///
/// Uses the standard variable-length byte-output contract; JSON bytes are not
/// null-terminated.
///
/// Safety: `center` must reference a null-terminated UTF-8 string; `out` must
/// reference `out_len` writable bytes, or be NULL when `out_len` is zero; both
/// count pointers must reference writable size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_data_next_issue_due_json(
    center: *const c_char,
    family: u32,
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
    const FN_NAME: &str = "sidereon_data_next_issue_due_json";
    clear_outputs!(
        [out_written, out_required; out => out_len],
        [],
        [crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center])]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let center = match center_from_c(FN_NAME, "center", center) {
            Ok(center) => center,
            Err(status) => return status,
        };
        let family = match family_from_c(FN_NAME, "family", family) {
            Ok(family) => family,
            Err(status) => return status,
        };
        let date = match ProductDate::new(year, month, day) {
            Ok(date) => date,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let now = match ProductDateTime::new(date, hour, minute, second) {
            Ok(now) => now,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let issue = match core_data::next_issue_due(center, family, now) {
            Ok(issue) => issue,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let value = serde_json::json!({
            "identity": product_identity_json(&issue.identity),
            "due_at": issue.due_at.to_string(),
            "covers": {
                "observed": nominal_coverage_interval_json(issue.covers.observed),
                "predicted": nominal_coverage_interval_json(issue.covers.predicted),
            },
        });
        let json = match serde_json::to_vec(&value) {
            Ok(json) => json,
            Err(error) => return map_generic_error(FN_NAME, error),
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            &json,
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Resolve the solution class for one supported center/product family.
///
/// Unlike the legacy center-wide classification, this reports IGS combined
/// final SP3 as `SIDEREON_SOLUTION_CLASS_FINAL` while preserving
/// `SIDEREON_SOLUTION_CLASS_BROADCAST` for IGS broadcast navigation.
/// Unsupported center/product combinations fail before acquisition.
///
/// `family` is one SidereonProductFamily_* value encoded as uint32_t.
///
/// Safety: `center` must reference a null-terminated UTF-8 string and
/// `out_solution_class` must reference writable storage.
/// Copy the bounded archive listing URLs answering "newest published issue"
/// for one center + product family, as a JSON array of strings.
///
/// At most two URLs, newest directory first (or one whole-tree listing);
/// never a polling loop. The output uses the standard variable-length byte
/// contract and is not null-terminated.
///
/// Safety: `center` must reference a null-terminated UTF-8 string; `out` must
/// reference `out_len` writable bytes, or may be NULL when `out_len` is zero;
/// the count pointers must reference writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_publication_listing_urls_json(
    center: *const c_char,
    family: u32,
    year: i32,
    month: u8,
    day: u8,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_publication_listing_urls_json";
    clear_outputs!(
        [out_written, out_required; out => out_len],
        [],
        [crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center])]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let center = match center_from_c(FN_NAME, "center", center) {
            Ok(center) => center,
            Err(status) => return status,
        };
        let family = match family_from_c(FN_NAME, "family", family) {
            Ok(family) => family,
            Err(status) => return status,
        };
        let date = match ProductDate::new(year, month, day) {
            Ok(date) => date,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let urls = match core_data::publication_listing_urls(center, family, date) {
            Ok(urls) => urls,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let json = match serde_json::to_string(&urls) {
            Ok(json) => json,
            Err(error) => return map_generic_error(FN_NAME, error),
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            json.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Parse an archive listing body and copy the newest published issue of one
/// center + product family as a JSON object, or JSON `null` when the listing
/// is readable but holds no object of the line.
///
/// Listing dialect detection is closed: a body that fits none of the
/// recognized listing surfaces is an error status, never an empty result -
/// a silent empty parse would be indistinguishable from "nothing
/// published". The JSON object carries `date` (`YYYY-MM-DD`), `issue`
/// (`HHMM`), `filename`, and `observed_at` (the archive-reported
/// modification text, verbatim, or `null`).
///
/// Safety: `center` and `listing_body` must reference null-terminated UTF-8
/// strings; `out` must reference `out_len` writable bytes, or may be NULL
/// when `out_len` is zero; the count pointers must reference writable size_t
/// values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_newest_published_product_json(
    center: *const c_char,
    family: u32,
    listing_body: *const c_char,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_newest_published_product_json";
    clear_outputs!(
        [out_written, out_required; out => out_len],
        [],
        [
            crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center]),
            crate::text_ranges(64 * 1024 * 1024, [listing_body])
        ]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let center = match center_from_c(FN_NAME, "center", center) {
            Ok(center) => center,
            Err(status) => return status,
        };
        let family = match family_from_c(FN_NAME, "family", family) {
            Ok(family) => family,
            Err(status) => return status,
        };
        // Listing bodies are bounded by the largest recorded surface (AIUB's
        // whole-tree CSV, ~41 MiB); 64 MiB matches the scoreboard's cap.
        let body =
            match parse_bounded_c_string(FN_NAME, "listing_body", listing_body, 64 * 1024 * 1024) {
                Ok(body) => body,
                Err(status) => return status,
            };
        let objects = match core_data::parse_archive_listing(&body) {
            Ok(objects) => objects,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let newest = match core_data::newest_published_product(center, family, &objects) {
            Ok(newest) => newest,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let json = match newest {
            None => "null".to_string(),
            Some(product) => {
                let value = serde_json::json!({
                    "date": format!(
                        "{:04}-{:02}-{:02}",
                        product.date.year, product.date.month, product.date.day
                    ),
                    "issue": product.issue,
                    "filename": product.filename,
                    "observed_at": product.observed_at,
                });
                match serde_json::to_string(&value) {
                    Ok(json) => json,
                    Err(error) => return map_generic_error(FN_NAME, error),
                }
            }
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            json.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Copy the ordered cross-line candidates for one predicted IONEX map date
/// as a JSON array.
///
/// Both CODE predicted lines cover the same map date, archived under
/// `CODE/IONO/PRD/` as `COD0OPSP0D` (one-day) and `COD0OPSP1D` (two-day), but
/// the two-day line is produced a day earlier, so `cod_prd2` is routinely
/// published while `cod_prd1` is still absent when CODE runs behind.
/// Candidates are ordered `cod_prd1` first, all cover the SAME map
/// date (never a neighboring day's map), and each keeps its own line
/// identity so resolved provenance names the line actually served. Each
/// element carries `center`, `date`, `sample`, `issue`, `filename`, and
/// `url`. The walk is opt-in; single-line requests keep their fail-closed
/// behavior.
///
/// Safety: a non-NULL `sample` must reference a null-terminated UTF-8
/// string; `out` must reference `out_len` writable bytes, or may be NULL
/// when `out_len` is zero; the count pointers must reference writable size_t
/// values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_predicted_ionex_line_candidates_json(
    year: i32,
    month: u8,
    day: u8,
    sample: *const c_char,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_predicted_ionex_line_candidates_json";
    clear_outputs!(
        [out_written, out_required; out => out_len],
        [],
        [crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [sample])]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let sample = if sample.is_null() {
            None
        } else {
            match parse_bounded_c_string(FN_NAME, "sample", sample, PRODUCT_TOKEN_C_BYTES) {
                Ok(sample) => Some(sample),
                Err(status) => return status,
            }
        };
        let date = match ProductDate::new(year, month, day) {
            Ok(date) => date,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let candidates = match core_data::predicted_ionex_line_candidates(date, sample.as_deref()) {
            Ok(candidates) => candidates,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let mut rows = Vec::with_capacity(candidates.len());
        for candidate in candidates {
            let filename = match candidate.canonical_filename() {
                Ok(filename) => filename,
                Err(error) => return map_catalog_error(FN_NAME, error),
            };
            let url = match candidate.archive_url() {
                Ok(url) => url,
                Err(error) => return map_catalog_error(FN_NAME, error),
            };
            rows.push(serde_json::json!({
                "center": candidate.center.code(),
                "date": format!(
                    "{:04}-{:02}-{:02}",
                    candidate.date.year, candidate.date.month, candidate.date.day
                ),
                "sample": candidate.sample,
                "issue": candidate.issue,
                "filename": filename,
                "url": url,
            }));
        }
        let json = match serde_json::to_string(&rows) {
            Ok(json) => json,
            Err(error) => return map_generic_error(FN_NAME, error),
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            json.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_solution_class(
    center: *const c_char,
    family: u32,
    out_solution_class: *mut SidereonSolutionClass,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_solution_class";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = match require_out(out_solution_class, FN_NAME, "out_solution_class") {
            Ok(out) => out,
            Err(status) => return status,
        };
        *out = SidereonSolutionClass::Final;
        let center = match center_from_c(FN_NAME, "center", center) {
            Ok(center) => center,
            Err(status) => return status,
        };
        let family = match family_from_c(FN_NAME, "family", family) {
            Ok(family) => family,
            Err(status) => return status,
        };
        match core_data::product_solution_class(center, family) {
            Ok(solution) => {
                *out = solution_from_core(solution);
                SidereonStatus::Ok
            }
            Err(error) => map_catalog_error(FN_NAME, error),
        }
    })
}

/// Copy the published default sampling token for a center/product/date.
///
/// This is the date-aware catalog query. It preserves historical cadence
/// transitions such as GFZ rapid SP3 changing from `15M` to `05M` on
/// 2021-05-18 and GFZ ultra-rapid changing on 2021-05-16. On ESA ultra-rapid's
/// issue-level transition date, this query reports the `0000`/start-of-day
/// default; product identity derivation also considers the requested issue.
/// The output uses the standard variable-length byte contract and is not
/// null-terminated.
///
/// `family` is one SidereonProductFamily_* value encoded as uint32_t.
///
/// Safety: `center` must reference a null-terminated UTF-8 string; `out` must
/// reference `out_len` writable bytes, or may be NULL when `out_len` is zero;
/// the count pointers must reference writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_default_sample_for_date(
    center: *const c_char,
    family: u32,
    year: i32,
    month: u8,
    day: u8,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_default_sample_for_date";
    clear_outputs!(
        [out_written, out_required; out => out_len],
        [],
        [crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center])]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let center = match center_from_c(FN_NAME, "center", center) {
            Ok(center) => center,
            Err(status) => return status,
        };
        let family = match family_from_c(FN_NAME, "family", family) {
            Ok(family) => family,
            Err(status) => return status,
        };
        let date = match ProductDate::new(year, month, day) {
            Ok(date) => date,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let sample = match core_data::default_sample_for_date(center, family, date) {
            Ok(sample) => sample,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            sample.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Copy every officially cataloged sampling token for a product date and issue.
///
/// This is the complete date- and issue-aware catalog query used by product
/// constructors. `out_len`, `out_written`, and `out_required` count
/// `SidereonProductSample` records, not bytes. Pass `(NULL, 0)` to obtain the
/// exact required count before allocating; no caller-selected token width is
/// involved.
///
/// For issue-based product lines, a NULL `issue` selects `0000`, matching
/// `sidereon_data_default_sample_for_date`. Product construction still requires
/// an explicit issue. Product lines without issues reject a non-NULL issue.
///
/// `family` is one SidereonProductFamily_* value encoded as uint32_t.
///
/// Safety: `center` must reference a null-terminated UTF-8 string; a non-NULL
/// `issue` must do the same; `out` must reference `out_len` writable records,
/// or may be NULL when `out_len` is zero; both count pointers must reference
/// writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_supported_samples(
    center: *const c_char,
    family: u32,
    year: i32,
    month: u8,
    day: u8,
    issue: *const c_char,
    out: *mut SidereonProductSample,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_supported_samples";
    clear_outputs!(
        [out_written, out_required; out => out_len],
        [],
        [
            crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center]),
            crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [issue])
        ]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let center = match center_from_c(FN_NAME, "center", center) {
            Ok(center) => center,
            Err(status) => return status,
        };
        let family = match family_from_c(FN_NAME, "family", family) {
            Ok(family) => family,
            Err(status) => return status,
        };
        let date = match ProductDate::new(year, month, day) {
            Ok(date) => date,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let issue = if issue.is_null() {
            None
        } else {
            match parse_bounded_c_string(FN_NAME, "issue", issue, PRODUCT_TOKEN_C_BYTES) {
                Ok(issue) => Some(issue),
                Err(status) => return status,
            }
        };
        let samples = match core_data::supported_samples(center, family, date, issue.as_deref()) {
            Ok(samples) => samples,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let samples = match samples
            .iter()
            .map(|sample| {
                fixed_text(FN_NAME, "sample", sample).map(|token| SidereonProductSample { token })
            })
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(samples) => samples,
            Err(status) => return status,
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            &samples,
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Return the cataloged relationship between an SP3 filename epoch and its
/// first content epoch.
///
/// `issue` follows the product catalog rules: it is required for centers
/// with issue times (the ultra-rapid ones and `wum_nrt`), must name a published
/// issue, and must be NULL for product lines without issue times. The signed
/// offset is added to the filename epoch to obtain the required first content
/// epoch. Both outputs describe the same catalog result.
///
/// Safety: `center` must reference a null-terminated UTF-8 string; a non-NULL
/// `issue` must do the same; both output pointers must reference writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_sp3_content_start_convention(
    center: *const c_char,
    year: i32,
    month: u8,
    day: u8,
    issue: *const c_char,
    out_convention: *mut SidereonSp3ContentStartConvention,
    out_content_start_offset_s: *mut i64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_sp3_content_start_convention";
    clear_outputs!(
        [out_convention, out_content_start_offset_s],
        [],
        [
            crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center]),
            crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [issue])
        ]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_convention = match require_out(out_convention, FN_NAME, "out_convention") {
            Ok(out) => out,
            Err(status) => return status,
        };
        let out_offset = match require_out(
            out_content_start_offset_s,
            FN_NAME,
            "out_content_start_offset_s",
        ) {
            Ok(out) => out,
            Err(status) => return status,
        };
        *out_convention = SidereonSp3ContentStartConvention::FilenameEpoch;
        *out_offset = 0;

        let center = match center_from_c(FN_NAME, "center", center) {
            Ok(center) => center,
            Err(status) => return status,
        };
        let date = match ProductDate::new(year, month, day) {
            Ok(date) => date,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let issue = if issue.is_null() {
            None
        } else {
            match parse_bounded_c_string(FN_NAME, "issue", issue, PRODUCT_TOKEN_C_BYTES) {
                Ok(issue) => Some(issue),
                Err(status) => return status,
            }
        };

        match core_data::sp3_content_start_convention(center, date, issue.as_deref()) {
            Ok(convention) => {
                let Some(c_convention) = sp3_content_start_from_core(convention) else {
                    set_last_error(format!(
                        "{FN_NAME}: the core returned a content-start convention not exposed by this C ABI"
                    ));
                    return SidereonStatus::InvalidArgument;
                };
                *out_convention = c_convention;
                *out_offset = convention.content_start_offset_s();
                SidereonStatus::Ok
            }
            Err(error) => map_catalog_error(FN_NAME, error),
        }
    })
}

/// Resolve an exact catalog product identity independently from distributor.
///
/// `family` is one of SidereonProductFamily_* encoded as uint32_t. Invalid
/// values fail closed with SIDEREON_STATUS_INVALID_ARGUMENT.
///
/// `sample` may be NULL to use the catalog default, including issue-aware
/// ultra-rapid transitions. `issue` may be NULL only for product lines
/// without issue times.
///
/// Safety: non-null text pointers must reference null-terminated UTF-8 strings;
/// `out_identity` must reference writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_identity(
    center: *const c_char,
    family: u32,
    year: i32,
    month: u8,
    day: u8,
    sample: *const c_char,
    issue: *const c_char,
    out_identity: *mut SidereonProductIdentity,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_identity";
    clear_outputs!(
        [out_identity],
        [],
        [
            crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center]),
            crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [sample, issue])
        ]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = match require_out(out_identity, FN_NAME, "out_identity") {
            Ok(out) => out,
            Err(status) => return status,
        };
        let product = match product_spec(
            FN_NAME,
            ProductInputs {
                center,
                family,
                year,
                month,
                day,
                sample,
                issue,
            },
        ) {
            Ok(product) => product,
            Err(status) => return status,
        };
        let identity = match product.identity() {
            Ok(identity) => identity,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        match identity_to_c(FN_NAME, &identity) {
            Ok(identity) => {
                *out = identity;
                SidereonStatus::Ok
            }
            Err(status) => status,
        }
    })
}

/// Copy the stable cache key derived from every exact identity field.
///
/// Uses the standard variable-length output contract; output is not
/// null-terminated.
///
/// Safety: `identity` and count pointers must be live; `out` must have
/// `out_len` writable bytes or be NULL when `out_len` is zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_identity_cache_key(
    identity: *const SidereonProductIdentity,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_identity_cache_key";
    clear_outputs!([out_written, out_required; out => out_len], [identity]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let identity = match require_ref(identity, FN_NAME, "identity")
            .and_then(|identity| identity_from_c(FN_NAME, identity))
        {
            Ok(identity) => identity,
            Err(status) => return status,
        };
        let key = match identity.key() {
            Ok(key) => key,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            key.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Root of the product cache layout, relative to the cache directory. Every
/// path of `sidereon_data_product_cache_relpath` is below it.
///
/// Uses the standard variable-length byte-output contract; the text is not
/// null-terminated.
///
/// Safety: `out` must have `out_len` writable bytes or be NULL when `out_len`
/// is zero; both count pointers must be live.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_cache_layout_root(
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_cache_layout_root";
    clear_outputs!([out_written, out_required; out => out_len], []);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            core_data::PRODUCT_CACHE_LAYOUT_ROOT.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Stable path of an identity and distributor below a product cache root:
/// `products/v1/<source>/<family>/<key>/<official filename>` with `/` as
/// separator.
///
/// The path names the entry of the identity; normally there is no file at the
/// path itself. The committed files are below
/// `<its directory>/.sidereon-cache-v3/entries/<entry id>/` and change with
/// every commit, so pass the path to `sidereon_exact_cache_open`,
/// `sidereon_exact_cache_open_single_flight` or
/// `sidereon_exact_cache_read_unlocked`. An identity with and one without a
/// format version have different paths. `source` is one of
/// SidereonDistributionSource_*. Delegates to
/// `ProductIdentity::cache_product_relpath`.
///
/// Uses the standard variable-length byte-output contract; the text is not
/// null-terminated.
///
/// Safety: `identity` and both count pointers must be live; `out` must have
/// `out_len` writable bytes or be NULL when `out_len` is zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_cache_relpath(
    identity: *const SidereonProductIdentity,
    source: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_cache_relpath";
    clear_outputs!([out_written, out_required; out => out_len], [identity]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let identity = c_try!(require_identity(FN_NAME, "identity", identity));
        let source = c_try!(source_from_c(FN_NAME, "source", source));
        let path = c_try!(identity
            .cache_product_relpath(source)
            .map_err(|error| map_catalog_error(FN_NAME, error)));
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            path.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

unsafe fn require_identity(
    fn_name: &str,
    label: &str,
    identity: *const SidereonProductIdentity,
) -> Result<ProductIdentity, SidereonStatus> {
    require_ref(identity, fn_name, label).and_then(|identity| identity_from_c(fn_name, identity))
}

/// Copy an identity without its format version, as the catalog gives it.
/// Delegates to `ProductIdentity::without_format_version`.
///
/// Safety: `identity` must be readable; `out_identity` must reference writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_identity_without_format_version(
    identity: *const SidereonProductIdentity,
    out_identity: *mut SidereonProductIdentity,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_identity_without_format_version";
    clear_outputs!([out_identity], [identity]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let identity = c_try!(require_identity(FN_NAME, "identity", identity));
        let open = c_try!(identity_to_c(FN_NAME, &identity.without_format_version()));
        *c_try!(require_out(out_identity, FN_NAME, "out_identity")) = open;
        SidereonStatus::Ok
    })
}

/// Whether `available` is a product that `requested` asks for.
///
/// Every field except the format version has to be equal. A request without a
/// format version accepts any version, also an unknown one. A stated version
/// accepts exactly the same version and never an unknown one. Delegates to
/// `ProductIdentity::is_satisfied_by`.
///
/// Safety: both identities must be readable; `out_satisfied` must reference
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_identity_is_satisfied_by(
    requested: *const SidereonProductIdentity,
    available: *const SidereonProductIdentity,
    out_satisfied: *mut bool,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_identity_is_satisfied_by";
    clear_outputs!([out_satisfied], [requested, available]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let requested = c_try!(require_identity(FN_NAME, "requested", requested));
        let available = c_try!(require_identity(FN_NAME, "available", available));
        *c_try!(require_out(out_satisfied, FN_NAME, "out_satisfied")) =
            requested.is_satisfied_by(&available);
        SidereonStatus::Ok
    })
}

/// Whether a cached entry may serve `requested` from `source`.
///
/// `entry_source` and `entry_resolved` are the distributor and the resolved
/// identity that the provenance of the entry states. The distributors have to
/// be equal and the resolved identity has to satisfy the request. The caller
/// still verifies the bytes and the commit record. Both sources are
/// SidereonDistributionSource_* values. Delegates to
/// `ProductIdentity::is_served_by_cached`.
///
/// Safety: both identities must be readable; `out_served` must reference
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_identity_is_served_by_cached(
    requested: *const SidereonProductIdentity,
    source: u32,
    entry_source: u32,
    entry_resolved: *const SidereonProductIdentity,
    out_served: *mut bool,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_identity_is_served_by_cached";
    clear_outputs!([out_served], [requested, entry_resolved]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let requested = c_try!(require_identity(FN_NAME, "requested", requested));
        let source = c_try!(source_from_c(FN_NAME, "source", source));
        let entry_source = c_try!(source_from_c(FN_NAME, "entry_source", entry_source));
        let resolved = c_try!(require_identity(FN_NAME, "entry_resolved", entry_resolved));
        *c_try!(require_out(out_served, FN_NAME, "out_served")) =
            requested.is_served_by_cached(source, entry_source, &resolved);
        SidereonStatus::Ok
    })
}

/// Copy the other identities whose cached entry may hold the product of a
/// request.
///
/// The format version is part of the cache key. After the entry of the request
/// itself is absent, read the entries of the returned identities in the
/// returned order and take the first that is complete and that
/// `sidereon_data_product_identity_is_served_by_cached` accepts. Leave a damaged
/// or refused entry as it is. A stated version gives the identity without one;
/// without a version, SP3 gives versions d, c, b and a, and IONEX gives 1.1 and
/// 1.0. Other families without a version give none. Delegates to
/// `ProductIdentity::cache_lookup_alternatives`.
///
/// Uses the standard variable-length output contract.
///
/// Safety: `identity` and both count pointers must be live; `out` must have
/// `out_len` writable elements or be NULL when `out_len` is zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_product_cache_lookup_alternatives(
    identity: *const SidereonProductIdentity,
    out: *mut SidereonProductIdentity,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_product_cache_lookup_alternatives";
    clear_outputs!([out_written, out_required; out => out_len], [identity]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let identity = c_try!(require_identity(FN_NAME, "identity", identity));
        let alternatives = c_try!(identity
            .cache_lookup_alternatives()
            .map_err(|error| map_catalog_error(FN_NAME, error)));
        let alternatives = alternatives
            .iter()
            .map(|identity| identity_to_c(FN_NAME, identity))
            .collect::<Result<Vec<_>, _>>();
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            &c_try!(alternatives),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Require available identities to be exactly the declared product set.
///
/// The expected set must be non-empty. Both inputs reject duplicates; missing
/// and undeclared identities fail. Comparison includes every identity field,
/// not only the official filename.
///
/// An expected identity with `has_format_version` 0 accepts the one available
/// identity that is equal in every other field. A stated version needs exactly
/// that version, and an available identity without a version does not satisfy
/// it. Stated versions are served first. If more than one available identity is
/// left for an expected identity without a version, none is chosen: the
/// expected identity is missing and all of them are unexpected. The order of
/// the lists has no influence, and the lists of the error payload are sorted by
/// identity.
///
/// For SP3 observed/predicted timing, use
/// `sidereon_sp3_prediction_summary`; catalog fields and issue times are not
/// substitutes for product record flags.
///
/// Safety: each pointer must reference `count` readable identities, or may be
/// NULL only when its count is zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_validate_exact_product_set(
    expected: *const SidereonProductIdentity,
    expected_count: usize,
    available: *const SidereonProductIdentity,
    available_count: usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_validate_exact_product_set";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let expected = match require_slice(expected, expected_count, FN_NAME, "expected") {
            Ok(values) => values,
            Err(status) => return status,
        };
        let available = match require_slice(available, available_count, FN_NAME, "available") {
            Ok(values) => values,
            Err(status) => return status,
        };
        let expected = match expected
            .iter()
            .map(|identity| identity_from_c(FN_NAME, identity))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(values) => values,
            Err(status) => return status,
        };
        let available = match available
            .iter()
            .map(|identity| identity_from_c(FN_NAME, identity))
            .collect::<Result<Vec<_>, _>>()
        {
            Ok(values) => values,
            Err(status) => return status,
        };
        match core_data::validate_exact_product_set(&expected, &available) {
            Ok(()) => SidereonStatus::Ok,
            Err(error) => map_exact_product_set_error(FN_NAME, error),
        }
    })
}

/// Resolve one explicit distributor for an exact catalog product.
///
/// This function performs no network or file IO. `original_url` is absent for
/// local-file and in-memory sources. `family` and `source` are the corresponding
/// SidereonProductFamily_* and SidereonDistributionSource_* values encoded as
/// uint32_t; invalid values fail closed.
///
/// Safety: non-null text pointers must reference null-terminated UTF-8 strings;
/// `out_location` must reference writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_distribution_location(
    center: *const c_char,
    family: u32,
    year: i32,
    month: u8,
    day: u8,
    sample: *const c_char,
    issue: *const c_char,
    source: u32,
    out_location: *mut SidereonDistributionLocation,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_data_distribution_location";
    clear_outputs!(
        [out_location],
        [],
        [
            crate::text_ranges(ANALYSIS_CENTER_C_BYTES, [center]),
            crate::text_ranges(PRODUCT_TOKEN_C_BYTES, [sample, issue])
        ]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = match require_out(out_location, FN_NAME, "out_location") {
            Ok(out) => out,
            Err(status) => return status,
        };
        let product = match product_spec(
            FN_NAME,
            ProductInputs {
                center,
                family,
                year,
                month,
                day,
                sample,
                issue,
            },
        ) {
            Ok(product) => product,
            Err(status) => return status,
        };
        let source = match source_from_c(FN_NAME, "source", source) {
            Ok(source) => source,
            Err(status) => return status,
        };
        let location = match product.distribution_location(source) {
            Ok(location) => location,
            Err(error) => return map_catalog_error(FN_NAME, error),
        };
        let original_url = location.original_url.as_deref().unwrap_or("");
        let converted = (|| {
            Ok::<_, SidereonStatus>(SidereonDistributionLocation {
                source: match source {
                    DistributionSource::Direct => SidereonDistributionSource::Direct,
                    DistributionSource::NasaCddis => SidereonDistributionSource::NasaCddis,
                    DistributionSource::LocalFile => SidereonDistributionSource::LocalFile,
                    DistributionSource::InMemory => SidereonDistributionSource::InMemory,
                },
                has_original_url: location.original_url.is_some(),
                original_url: fixed_text(FN_NAME, "original_url", original_url)?,
                archive_filename: fixed_text(
                    FN_NAME,
                    "archive_filename",
                    &location.archive_filename,
                )?,
                compression: compression_from_core(location.compression),
            })
        })();
        match converted {
            Ok(location) => {
                *out = location;
                SidereonStatus::Ok
            }
            Err(status) => status,
        }
    })
}

/// Initialize exact-cache single-flight options with the engine defaults.
///
/// The defaults are a 50 ms poll interval, 5 s heartbeat interval, 30 s
/// liveness timeout, and 30 minute total wait timeout. This also initializes
/// the required `struct_size` and `abi_version` guards.
///
/// Safety: `out_options` must point to writable storage for one
/// SidereonExactCacheSingleFlightOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_single_flight_options_init(
    out_options: *mut SidereonExactCacheSingleFlightOptions,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_single_flight_options_init";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = match require_out(out_options, FN_NAME, "out_options") {
            Ok(out) => out,
            Err(status) => return status,
        };
        *out = default_single_flight_options();
        SidereonStatus::Ok
    })
}

/// Open one exact identity/source cache with bounded single-flight coordination.
///
/// A successful call writes either Hit and one owned `out_entry`, or Owner and
/// one owned `out_owner`; the other handle output remains NULL. Only an owner
/// should fetch and validate bytes. Acquisition waiting, owner liveness, and
/// every filesystem transition are performed by the Rust engine.
///
/// `source` is one SidereonDistributionSource_* value encoded as uint32_t.
/// `options` may be NULL for engine defaults. A non-NULL options struct must
/// have been initialized by `sidereon_exact_cache_single_flight_options_init`.
/// A live owner that does not publish before `wait_timeout_ms` produces
/// SIDEREON_STATUS_TIMEOUT and does not grant ownership to this caller.
///
/// Safety: `stable_path` and `identity` must be readable; all three output
/// pointers must reference writable storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_exact_cache_open_single_flight(
    stable_path: *const c_char,
    identity: *const SidereonProductIdentity,
    source: u32,
    options: *const SidereonExactCacheSingleFlightOptions,
    out_result: *mut SidereonExactCacheOpenResult,
    out_entry: *mut *mut SidereonExactCacheEntry,
    out_owner: *mut *mut SidereonExactCacheOwner,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_open_single_flight";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        if !out_result.is_null() {
            *out_result = SidereonExactCacheOpenResult::Hit;
        }
        if !out_entry.is_null() {
            *out_entry = ptr::null_mut();
        }
        if !out_owner.is_null() {
            *out_owner = ptr::null_mut();
        }
        let result = match require_out(out_result, FN_NAME, "out_result") {
            Ok(result) => result,
            Err(status) => return status,
        };
        let entry_out = match require_out(out_entry, FN_NAME, "out_entry") {
            Ok(out) => out,
            Err(status) => return status,
        };
        let owner_out = match require_out(out_owner, FN_NAME, "out_owner") {
            Ok(out) => out,
            Err(status) => return status,
        };
        let stable_path = match parse_bounded_c_string(FN_NAME, "stable_path", stable_path, 4096) {
            Ok(path) => path,
            Err(status) => return status,
        };
        let identity = match require_ref(identity, FN_NAME, "identity")
            .and_then(|identity| identity_from_c(FN_NAME, identity))
        {
            Ok(identity) => identity,
            Err(status) => return status,
        };
        let source = match source_from_c(FN_NAME, "source", source) {
            Ok(source) => source,
            Err(status) => return status,
        };
        let options = match single_flight_options_from_c(FN_NAME, options) {
            Ok(options) => options,
            Err(status) => return status,
        };
        let cache = match ExactProductCache::new(stable_path, identity, source) {
            Ok(cache) => cache,
            Err(error) => return map_cache_error(FN_NAME, error),
        };
        match cache.open_single_flight(options) {
            Ok(ExactCacheOpen::Hit(entry)) => {
                *result = SidereonExactCacheOpenResult::Hit;
                write_boxed_handle(entry_out, SidereonExactCacheEntry { entry });
                SidereonStatus::Ok
            }
            Ok(ExactCacheOpen::Owner(owner)) => {
                *result = SidereonExactCacheOpenResult::Owner;
                write_boxed_handle(owner_out, SidereonExactCacheOwner { owner: Some(owner) });
                SidereonStatus::Ok
            }
            Err(error) => map_cache_error(FN_NAME, error),
        }
    })
}

/// Begin a single-flight open that the caller drives by polling.
///
/// The protocol and the results are those of
/// `sidereon_exact_cache_open_single_flight`, but no call sleeps, so a caller can
/// wait on its own scheduler. The total wait counts from this call. A caller that
/// begins again after refusing a hit passes what is left of its own total wait.
///
/// `source` is one SidereonDistributionSource_* value encoded as uint32_t.
/// `options` may be NULL for the engine's defaults. `wait_timeout_ms` 0 is allowed
/// here: the first poll then gives no Wait. `replace_entry` is NULL or the
/// identifier of a committed entry the caller read and refused; that entry counts
/// as a miss. With `replace_unreadable` a commit whose entry cannot be read or
/// verified counts as a miss instead of giving its error.
///
/// Safety: `stable_path` and `identity` must be readable; `options` and
/// `replace_entry` must be readable or NULL; `out_flight` must be writable storage
/// for one handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_flight_begin(
    stable_path: *const c_char,
    identity: *const SidereonProductIdentity,
    source: u32,
    options: *const SidereonExactCacheSingleFlightOptions,
    replace_entry: *const c_char,
    replace_unreadable: bool,
    out_flight: *mut *mut SidereonExactCacheFlight,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_flight_begin";
    clear_outputs!([out_flight], [identity, options]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_flight = c_try!(require_out(out_flight, FN_NAME, "out_flight"));
        *out_flight = ptr::null_mut();
        let stable_path = c_try!(parse_bounded_c_string(
            FN_NAME,
            "stable_path",
            stable_path,
            4096
        ));
        let identity = c_try!(require_ref(identity, FN_NAME, "identity")
            .and_then(|identity| identity_from_c(FN_NAME, identity)));
        let source = c_try!(source_from_c(FN_NAME, "source", source));
        let options = c_try!(single_flight_options_from_c(FN_NAME, options));
        let mut request = ExactCacheFlightRequest::default();
        request.replace_unreadable = replace_unreadable;
        if !replace_entry.is_null() {
            request.replace_entry = Some(c_try!(parse_bounded_c_string(
                FN_NAME,
                "replace_entry",
                replace_entry,
                64
            )));
        }
        match ExactProductCache::new(stable_path, identity, source)
            .and_then(|cache| cache.begin_single_flight(options, request))
        {
            Ok(inner) => {
                write_boxed_handle(out_flight, SidereonExactCacheFlight { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_cache_error(FN_NAME, error),
        }
    })
}

/// Take one step of a single-flight open: a hit, the ownership, or the time to
/// wait before the next call.
///
/// The call does not sleep and does not wait for a lock. A hit writes one owned
/// `out_entry`, the ownership one owned `out_owner`; the other handle stays NULL.
/// `out_wait_ns` is the time to wait in nanoseconds with
/// SIDEREON_EXACT_CACHE_FLIGHT_STEP_WAIT and 0 otherwise. When the total wait is
/// over, the status is SIDEREON_STATUS_TIMEOUT. The flight needs exclusive access
/// for the call.
///
/// Safety: `flight` must be a live handle; the four output pointers must reference
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_flight_poll(
    flight: *mut SidereonExactCacheFlight,
    out_step: *mut SidereonExactCacheFlightStep,
    out_entry: *mut *mut SidereonExactCacheEntry,
    out_owner: *mut *mut SidereonExactCacheOwner,
    out_wait_ns: *mut u64,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_flight_poll";
    clear_outputs!([out_step, out_entry, out_owner, out_wait_ns], [flight]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let step_out = c_try!(require_out(out_step, FN_NAME, "out_step"));
        let entry_out = c_try!(require_out(out_entry, FN_NAME, "out_entry"));
        let owner_out = c_try!(require_out(out_owner, FN_NAME, "out_owner"));
        let wait_out = c_try!(require_out(out_wait_ns, FN_NAME, "out_wait_ns"));
        let flight = c_try!(require_mut(flight, FN_NAME, "flight"));
        match flight.inner.poll() {
            Ok(ExactCacheFlightStep::Hit(entry)) => {
                *step_out = SidereonExactCacheFlightStep::Hit;
                write_boxed_handle(entry_out, SidereonExactCacheEntry { entry });
            }
            Ok(ExactCacheFlightStep::Owner(owner)) => {
                *step_out = SidereonExactCacheFlightStep::Owner;
                write_boxed_handle(owner_out, SidereonExactCacheOwner { owner: Some(owner) });
            }
            Ok(ExactCacheFlightStep::Wait(duration)) => {
                *step_out = SidereonExactCacheFlightStep::Wait;
                *wait_out = u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX);
            }
            Ok(_) => *step_out = SidereonExactCacheFlightStep::Other,
            Err(error) => return map_cache_error(FN_NAME, error),
        }
        SidereonStatus::Ok
    })
}

/// Release a single-flight open. NULL is a no-op. Entries and owners it gave stay
/// valid.
///
/// Safety: `flight` must be NULL or a live handle from
/// `sidereon_exact_cache_flight_begin`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_flight_free(flight: *mut SidereonExactCacheFlight) {
    free_boxed(flight);
}

/// Initialize prune options with the engine's defaults: no limit, a path grace of
/// one hour, and no dry run. A prune without a limit is refused, so at least one
/// limit has to be set after this call.
///
/// Safety: `out_options` must point to writable storage for one
/// SidereonExactCachePruneOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_prune_options_init(
    out_options: *mut SidereonExactCachePruneOptions,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_prune_options_init";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_options, FN_NAME, "out_options"));
        let defaults = ExactCachePruneOptions::default();
        *out = SidereonExactCachePruneOptions {
            struct_size: std::mem::size_of::<SidereonExactCachePruneOptions>() as u32,
            abi_version: SIDEREON_EXACT_CACHE_PRUNE_OPTIONS_ABI_VERSION,
            has_max_age: defaults.max_age.is_some(),
            max_age_ms: defaults.max_age.map_or(0, |age| age.as_millis() as u64),
            has_max_total_bytes: defaults.max_total_bytes.is_some(),
            max_total_bytes: defaults.max_total_bytes.unwrap_or_default(),
            path_grace_ms: defaults.path_grace.as_millis() as u64,
            dry_run: defaults.dry_run,
        };
        SidereonStatus::Ok
    })
}

unsafe fn prune_options_from_c(
    fn_name: &str,
    options: *const SidereonExactCachePruneOptions,
) -> Result<ExactCachePruneOptions, SidereonStatus> {
    let options = require_ref(options, fn_name, "options")?;
    let expected_size = std::mem::size_of::<SidereonExactCachePruneOptions>();
    if options.struct_size as usize != expected_size {
        set_last_error(format!(
            "{fn_name}: options struct_size must be {expected_size}"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    if options.abi_version != SIDEREON_EXACT_CACHE_PRUNE_OPTIONS_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported options abi_version {}",
            options.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let mut out = ExactCachePruneOptions::default();
    out.max_age = options
        .has_max_age
        .then(|| Duration::from_millis(options.max_age_ms));
    out.max_total_bytes = options
        .has_max_total_bytes
        .then_some(options.max_total_bytes);
    out.path_grace = Duration::from_millis(options.path_grace_ms);
    out.dry_run = options.dry_run;
    Ok(out)
}

fn map_prune_error(fn_name: &str, error: ExactCachePruneError) -> SidereonStatus {
    let value = match &error {
        ExactCachePruneError::NoLimit => cache_node("prune_no_limit", serde_json::json!({})),
        ExactCachePruneError::UnsupportedPlatform => {
            cache_node("unsupported_platform", serde_json::json!({}))
        }
        ExactCachePruneError::Io { operation, source } => cache_node(
            "io",
            serde_json::json!({
                "operation": operation,
                "raw_os_error": source.raw_os_error(),
                "kind": format!("{:?}", source.kind()),
                "message": source.to_string(),
            }),
        ),
        other => cache_node("unknown", serde_json::json!({"message": other.to_string()})),
    };
    record_engine_error(SidereonEngineErrorFamily::ExactCache, fn_name, value);
    set_last_error(format!("{fn_name}: {error}"));
    SidereonStatus::InvalidArgument
}

/// Remove committed exact-cache entries by age and total size.
///
/// The prune covers `products/v1/<source>/<family>/<key>/` below `cache_root`, the
/// layout of `sidereon_data_product_cache_relpath`. A cache at a path of another
/// form is not found. A missing root is an empty cache.
///
/// First every entry committed at least the maximum age ago is selected, then the
/// oldest commits until the total fits. The age counts from the commit and not
/// from the last use. An entry is retired first: new opens miss, but its files
/// stay for the path grace, because a caller may hold the path of an earlier hit.
/// The first prune after that deletes them, so disk space is normally freed by the
/// second call. Entries that another process has locked or is fetching are
/// skipped, and the prune never waits for a lock.
///
/// `options` is required and needs at least one limit. A failure at one entry is
/// an item of the report, not an error of the call.
///
/// Safety: `cache_root` must be a null-terminated path; `options` must be readable;
/// `out_report` must be writable storage for one handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_prune(
    cache_root: *const c_char,
    options: *const SidereonExactCachePruneOptions,
    out_report: *mut *mut SidereonExactCachePruneReport,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_prune";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out_report = c_try!(require_out(out_report, FN_NAME, "out_report"));
        *out_report = ptr::null_mut();
        let root = c_try!(parse_bounded_c_string(
            FN_NAME,
            "cache_root",
            cache_root,
            4096
        ));
        let options = c_try!(prune_options_from_c(FN_NAME, options));
        match prune_exact_cache(std::path::Path::new(&root), &options) {
            Ok(inner) => {
                write_boxed_handle(out_report, SidereonExactCachePruneReport { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_prune_error(FN_NAME, error),
        }
    })
}

/// Counts of a prune report.
///
/// Safety: `report` must be a live handle; `out_summary` must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_prune_report_summary(
    report: *const SidereonExactCachePruneReport,
    out_summary: *mut SidereonExactCachePruneSummary,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_prune_report_summary";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_summary, FN_NAME, "out_summary"));
        *out = SidereonExactCachePruneSummary::default();
        let report = &c_try!(require_ref(report, FN_NAME, "report")).inner;
        *out = SidereonExactCachePruneSummary {
            dry_run: report.dry_run,
            entries_seen: report.entries_seen,
            bytes_before: report.bytes_before,
            bytes_after: report.bytes_after,
            bytes_retired: report.bytes_retired,
            bytes_removed: report.bytes_removed,
            bytes_over_limit: report.bytes_over_limit,
            bytes_uncommitted: report.bytes_uncommitted,
            item_count: report.items.len(),
            untouched_count: report.untouched.len(),
        };
        SidereonStatus::Ok
    })
}

fn prune_item_to_c(item: &ExactCachePruneItem) -> SidereonExactCachePruneItem {
    let committed = item.committed_at.map(system_time_parts);
    SidereonExactCachePruneItem {
        bytes: item.bytes,
        has_committed_at: committed.is_some(),
        committed_at_unix_seconds: committed.map_or(0, |(seconds, _)| seconds),
        committed_at_nanoseconds: committed.map_or(0, |(_, nanoseconds)| nanoseconds),
        reason: match item.reason {
            ExactCachePruneReason::Age => SidereonExactCachePruneReason::Age,
            ExactCachePruneReason::TotalSize => SidereonExactCachePruneReason::TotalSize,
            ExactCachePruneReason::Abandoned => SidereonExactCachePruneReason::Abandoned,
            _ => SidereonExactCachePruneReason::Other,
        } as u32,
        action: match item.action {
            ExactCachePruneAction::Retired => SidereonExactCachePruneAction::Retired,
            ExactCachePruneAction::Removed => SidereonExactCachePruneAction::Removed,
            ExactCachePruneAction::SkippedLocked => SidereonExactCachePruneAction::SkippedLocked,
            ExactCachePruneAction::SkippedInFlight => {
                SidereonExactCachePruneAction::SkippedInFlight
            }
            ExactCachePruneAction::SkippedChanged => SidereonExactCachePruneAction::SkippedChanged,
            ExactCachePruneAction::Failed => SidereonExactCachePruneAction::Failed,
            _ => SidereonExactCachePruneAction::Other,
        } as u32,
        has_detail: item.detail.is_some(),
    }
}

/// Whole seconds since 1970, rounded down, and the nanoseconds after them.
fn system_time_parts(time: std::time::SystemTime) -> (i64, u32) {
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => (after.as_secs() as i64, after.subsec_nanos()),
        Err(before) => {
            let before = before.duration();
            let part = Duration::from_nanos(u64::from(before.subsec_nanos()));
            let seconds = -(before.as_secs() as i64);
            if part.is_zero() {
                (seconds, 0)
            } else {
                (seconds - 1, (Duration::from_secs(1) - part).subsec_nanos())
            }
        }
    }
}

fn prune_index_error(fn_name: &str, index: usize, count: usize) -> SidereonStatus {
    set_last_error(format!(
        "{fn_name}: index {index} is out of range for {count} entries"
    ));
    SidereonStatus::InvalidArgument
}

/// Copy one selected entry of a prune report, in the order the prune handled them.
///
/// Safety: `report` must be a live handle; `out_item` must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_prune_report_item(
    report: *const SidereonExactCachePruneReport,
    index: usize,
    out_item: *mut SidereonExactCachePruneItem,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_prune_report_item";
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_item, FN_NAME, "out_item"));
        *out = SidereonExactCachePruneItem::default();
        let items = &c_try!(require_ref(report, FN_NAME, "report")).inner.items;
        let Some(item) = items.get(index) else {
            return prune_index_error(FN_NAME, index, items.len());
        };
        *out = prune_item_to_c(item);
        SidereonStatus::Ok
    })
}

/// Copy one text of a selected entry. `text` is a SidereonExactCachePruneText
/// value encoded as uint32_t. The detail of an item without one is empty.
///
/// Uses the standard variable-length byte-output contract; the text is not
/// null-terminated.
///
/// Safety: `report` must be a live handle; `out` must have `out_len` writable bytes
/// or be NULL when `out_len` is zero; both count pointers must be live.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_prune_report_item_text(
    report: *const SidereonExactCachePruneReport,
    index: usize,
    text: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_prune_report_item_text";
    clear_outputs!([out_written, out_required; out => out_len], [report]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let items = &c_try!(require_ref(report, FN_NAME, "report")).inner.items;
        let Some(item) = items.get(index) else {
            return prune_index_error(FN_NAME, index, items.len());
        };
        let value = match text {
            t if t == SidereonExactCachePruneText::RelativePath as u32 => &item.relative_path,
            t if t == SidereonExactCachePruneText::Source as u32 => &item.source,
            t if t == SidereonExactCachePruneText::Detail as u32 => {
                item.detail.as_deref().unwrap_or_default()
            }
            other => return invalid_discriminant(FN_NAME, "text", other),
        };
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            value.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy one text of a path the prune left alone because it is not part of the
/// cache layout. `text` is SIDEREON_EXACT_CACHE_PRUNE_TEXT_RELATIVE_PATH or
/// SIDEREON_EXACT_CACHE_PRUNE_TEXT_DETAIL encoded as uint32_t. The paths are
/// sorted.
///
/// Uses the standard variable-length byte-output contract; the text is not
/// null-terminated.
///
/// Safety: `report` must be a live handle; `out` must have `out_len` writable bytes
/// or be NULL when `out_len` is zero; both count pointers must be live.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_prune_report_untouched_text(
    report: *const SidereonExactCachePruneReport,
    index: usize,
    text: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_prune_report_untouched_text";
    clear_outputs!([out_written, out_required; out => out_len], [report]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN_NAME, out_written, out_required));
        let paths = &c_try!(require_ref(report, FN_NAME, "report"))
            .inner
            .untouched;
        let Some(path) = paths.get(index) else {
            return prune_index_error(FN_NAME, index, paths.len());
        };
        let value = match text {
            t if t == SidereonExactCachePruneText::RelativePath as u32 => &path.relative_path,
            t if t == SidereonExactCachePruneText::Detail as u32 => &path.detail,
            other => return invalid_discriminant(FN_NAME, "text", other),
        };
        c_try!(copy_prefix_to_c(
            FN_NAME,
            "out",
            value.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Release a prune report. NULL is a no-op.
///
/// Safety: `report` must be NULL or a live handle from
/// `sidereon_exact_cache_prune`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_prune_report_free(
    report: *mut SidereonExactCachePruneReport,
) {
    free_boxed(report);
}

/// Refresh one single-flight owner's liveness heartbeat immediately.
///
/// Safety: `owner` must be a live, unpublished owner handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_owner_heartbeat(
    owner: *const SidereonExactCacheOwner,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_owner_heartbeat";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let owner = match require_ref(owner, FN_NAME, "owner") {
            Ok(owner) => owner,
            Err(status) => return status,
        };
        let Some(owner) = owner.owner.as_ref() else {
            set_last_error(format!("{FN_NAME}: owner is closed"));
            return SidereonStatus::InvalidArgument;
        };
        match owner.heartbeat() {
            Ok(()) => SidereonStatus::Ok,
            Err(error) => map_cache_error(FN_NAME, error),
        }
    })
}

/// Publish validated bytes and close one single-flight owner.
///
/// Product semantics must be validated before this call. Once the core publish
/// attempt begins the owner is closed, including when the core reports an
/// error. The caller must still release the owner allocation with
/// `sidereon_exact_cache_owner_free` and owns the returned entry on success.
/// C argument-validation failures leave the owner open for a corrected call.
///
/// Safety: each byte pointer must reference its declared length; `owner` must
/// be a live handle; `out_entry` must be writable storage for one handle
/// pointer.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_exact_cache_owner_publish(
    owner: *mut SidereonExactCacheOwner,
    product: *const u8,
    product_len: usize,
    archive: *const u8,
    archive_len: usize,
    provenance: *const u8,
    provenance_len: usize,
    out_entry: *mut *mut SidereonExactCacheEntry,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_owner_publish";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = match require_out(out_entry, FN_NAME, "out_entry") {
            Ok(out) => out,
            Err(status) => return status,
        };
        *out = ptr::null_mut();
        let product = match require_slice(product, product_len, FN_NAME, "product") {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        let archive = match require_slice(archive, archive_len, FN_NAME, "archive") {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        let provenance = match require_slice(provenance, provenance_len, FN_NAME, "provenance") {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        let owner = match require_mut(owner, FN_NAME, "owner") {
            Ok(owner) => owner,
            Err(status) => return status,
        };
        let Some(owner) = owner.owner.take() else {
            set_last_error(format!("{FN_NAME}: owner is closed"));
            return SidereonStatus::InvalidArgument;
        };
        match owner.publish(product, archive, provenance) {
            Ok(entry) => {
                write_boxed_handle(out, SidereonExactCacheEntry { entry });
                SidereonStatus::Ok
            }
            Err(error) => map_cache_error(FN_NAME, error),
        }
    })
}

/// Release a single-flight owner handle. NULL is a no-op.
///
/// Releasing an unpublished owner abandons acquisition and best-effort removes
/// its in-flight marker.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_owner_free(owner: *mut SidereonExactCacheOwner) {
    free_boxed(owner);
}

/// Open one exact identity/source cache and acquire its bounded cross-process lock.
///
/// `source` is one SidereonDistributionSource_* value encoded as uint32_t.
///
/// `stable_path` names the official product below its identity/source cache
/// directory. The returned handle owns the lock until
/// `sidereon_exact_cache_free` is called.
///
/// Safety: `stable_path` and `identity` must be readable; `out_cache` must be
/// writable storage for one handle pointer.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_open(
    stable_path: *const c_char,
    identity: *const SidereonProductIdentity,
    source: u32,
    timeout_ms: u64,
    out_cache: *mut *mut SidereonExactCache,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_open";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let out = match require_out(out_cache, FN_NAME, "out_cache") {
            Ok(out) => out,
            Err(status) => return status,
        };
        *out = ptr::null_mut();
        let stable_path = match parse_bounded_c_string(FN_NAME, "stable_path", stable_path, 4096) {
            Ok(path) => path,
            Err(status) => return status,
        };
        let identity = match require_ref(identity, FN_NAME, "identity")
            .and_then(|identity| identity_from_c(FN_NAME, identity))
        {
            Ok(identity) => identity,
            Err(status) => return status,
        };
        let source = match source_from_c(FN_NAME, "source", source) {
            Ok(source) => source,
            Err(status) => return status,
        };
        let cache = match ExactProductCache::new(stable_path, identity, source) {
            Ok(cache) => cache,
            Err(error) => return map_cache_error(FN_NAME, error),
        };
        let guard = match cache.lock(Duration::from_millis(timeout_ms)) {
            Ok(guard) => guard,
            Err(error) => return map_cache_error(FN_NAME, error),
        };
        write_boxed_handle(
            out,
            SidereonExactCache {
                cache,
                guard: Some(guard),
            },
        );
        SidereonStatus::Ok
    })
}

/// Read the current digest-verified immutable cache entry.
///
/// A cache miss returns `SIDEREON_STATUS_OK`, writes false to `out_hit`, and
/// leaves `out_entry` NULL. Corruption, an incomplete entry, or an
/// identity/source mismatch is an error, never a miss.
///
/// Safety: all pointers must be live and writable as documented.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_read(
    cache: *const SidereonExactCache,
    out_hit: *mut bool,
    out_entry: *mut *mut SidereonExactCacheEntry,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_read";
    clear_outputs!([out_hit, out_entry], [cache]);
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let cache = match require_ref(cache, FN_NAME, "cache") {
            Ok(cache) => cache,
            Err(status) => return status,
        };
        if cache.guard.is_none() {
            set_last_error(format!("{FN_NAME}: cache lock is closed"));
            return SidereonStatus::InvalidArgument;
        }
        let hit = match require_out(out_hit, FN_NAME, "out_hit") {
            Ok(hit) => hit,
            Err(status) => return status,
        };
        let out = match require_out(out_entry, FN_NAME, "out_entry") {
            Ok(out) => out,
            Err(status) => return status,
        };
        *hit = false;
        *out = ptr::null_mut();
        match cache.cache.read() {
            Ok(None) => SidereonStatus::Ok,
            Ok(Some(entry)) => {
                *hit = true;
                write_boxed_handle(out, SidereonExactCacheEntry { entry });
                SidereonStatus::Ok
            }
            Err(error) => map_cache_error(FN_NAME, error),
        }
    })
}

/// Read the current digest-verified immutable cache entry without acquiring
/// the writer lock.
///
/// This is the read-only counterpart to `sidereon_exact_cache_open`. The
/// single atomic commit marker ensures a reader observes either the previous
/// complete entry or the newly committed complete entry while a cooperating
/// writer publishes. Miss and error behavior matches
/// `sidereon_exact_cache_read`.
/// `source` is one SidereonDistributionSource_* value encoded as uint32_t.
///
/// Safety: `stable_path` and `identity` must be readable; `out_hit` and
/// `out_entry` must be writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_read_unlocked(
    stable_path: *const c_char,
    identity: *const SidereonProductIdentity,
    source: u32,
    out_hit: *mut bool,
    out_entry: *mut *mut SidereonExactCacheEntry,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_read_unlocked";
    clear_outputs!(
        [out_hit, out_entry],
        [identity],
        [crate::text_ranges(4096, [stable_path])]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let hit = match require_out(out_hit, FN_NAME, "out_hit") {
            Ok(hit) => hit,
            Err(status) => return status,
        };
        let out = match require_out(out_entry, FN_NAME, "out_entry") {
            Ok(out) => out,
            Err(status) => return status,
        };
        *hit = false;
        *out = ptr::null_mut();
        let stable_path = match parse_bounded_c_string(FN_NAME, "stable_path", stable_path, 4096) {
            Ok(path) => path,
            Err(status) => return status,
        };
        let identity = match require_ref(identity, FN_NAME, "identity")
            .and_then(|identity| identity_from_c(FN_NAME, identity))
        {
            Ok(identity) => identity,
            Err(status) => return status,
        };
        let source = match source_from_c(FN_NAME, "source", source) {
            Ok(source) => source,
            Err(status) => return status,
        };
        let cache = match ExactProductCache::new(stable_path, identity, source) {
            Ok(cache) => cache,
            Err(error) => return map_cache_error(FN_NAME, error),
        };
        match cache.read() {
            Ok(None) => SidereonStatus::Ok,
            Ok(Some(entry)) => {
                *hit = true;
                write_boxed_handle(out, SidereonExactCacheEntry { entry });
                SidereonStatus::Ok
            }
            Err(error) => map_cache_error(FN_NAME, error),
        }
    })
}

/// Publish validated product, distributor archive, and provenance bytes as one
/// immutable cache transaction.
///
/// Product semantics must be validated before this call. The shared cache
/// binds the full identity/source and all three byte digests in the commit.
///
/// Safety: each byte pointer must reference its declared length; `cache` must
/// be live; `out_entry` must be writable storage for a handle pointer.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_exact_cache_publish(
    cache: *const SidereonExactCache,
    product: *const u8,
    product_len: usize,
    archive: *const u8,
    archive_len: usize,
    provenance: *const u8,
    provenance_len: usize,
    out_entry: *mut *mut SidereonExactCacheEntry,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_publish";
    clear_outputs!(
        [out_entry],
        [cache, product => product_len, archive => archive_len, provenance => provenance_len]
    );
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let cache = match require_ref(cache, FN_NAME, "cache") {
            Ok(cache) => cache,
            Err(status) => return status,
        };
        let Some(guard) = cache.guard.as_ref() else {
            set_last_error(format!("{FN_NAME}: cache lock is closed"));
            return SidereonStatus::InvalidArgument;
        };
        let product = match require_slice(product, product_len, FN_NAME, "product") {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        let archive = match require_slice(archive, archive_len, FN_NAME, "archive") {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        let provenance = match require_slice(provenance, provenance_len, FN_NAME, "provenance") {
            Ok(bytes) => bytes,
            Err(status) => return status,
        };
        let out = match require_out(out_entry, FN_NAME, "out_entry") {
            Ok(out) => out,
            Err(status) => return status,
        };
        *out = ptr::null_mut();
        match cache.cache.publish(guard, product, archive, provenance) {
            Ok(entry) => {
                write_boxed_handle(out, SidereonExactCacheEntry { entry });
                SidereonStatus::Ok
            }
            Err(error) => map_cache_error(FN_NAME, error),
        }
    })
}

/// Remove unreferenced transaction artifacts under the held cache lock.
///
/// Safety: `cache` must be a live handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_cleanup(
    cache: *const SidereonExactCache,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_cleanup";
    engine_error_operation_boundary(FN_NAME, SidereonStatus::Panic, || {
        let cache = match require_ref(cache, FN_NAME, "cache") {
            Ok(cache) => cache,
            Err(status) => return status,
        };
        let Some(guard) = cache.guard.as_ref() else {
            set_last_error(format!("{FN_NAME}: cache lock is closed"));
            return SidereonStatus::InvalidArgument;
        };
        match cache.cache.cleanup_abandoned(guard) {
            Ok(()) => SidereonStatus::Ok,
            Err(error) => map_cache_error(FN_NAME, error),
        }
    })
}

#[derive(Clone, Copy)]
enum ExactCacheComponent {
    Product,
    Archive,
    Provenance,
}

fn cache_component_from_c(
    fn_name: &str,
    value: u32,
) -> Result<ExactCacheComponent, SidereonStatus> {
    match value {
        value if value == SidereonExactCacheComponent::Product as u32 => {
            Ok(ExactCacheComponent::Product)
        }
        value if value == SidereonExactCacheComponent::Archive as u32 => {
            Ok(ExactCacheComponent::Archive)
        }
        value if value == SidereonExactCacheComponent::Provenance as u32 => {
            Ok(ExactCacheComponent::Provenance)
        }
        _ => Err(invalid_discriminant(fn_name, "component", value)),
    }
}

fn entry_component_bytes(entry: &SidereonExactCacheEntry, component: ExactCacheComponent) -> &[u8] {
    match component {
        ExactCacheComponent::Product => &entry.entry.product,
        ExactCacheComponent::Archive => &entry.entry.archive,
        ExactCacheComponent::Provenance => &entry.entry.provenance,
    }
}

fn entry_component_path(
    entry: &SidereonExactCacheEntry,
    component: ExactCacheComponent,
) -> Vec<u8> {
    let path = match component {
        ExactCacheComponent::Product => &entry.entry.product_path,
        ExactCacheComponent::Archive => &entry.entry.archive_path,
        ExactCacheComponent::Provenance => &entry.entry.provenance_path,
    };
    path.to_string_lossy().as_bytes().to_vec()
}

/// Copy one authenticated byte component from a verified cache entry.
///
/// `component` is one SidereonExactCacheComponent_* value encoded as uint32_t.
///
/// Uses the standard variable-length output contract; output is not
/// null-terminated.
///
/// Safety: `entry` and count pointers must be live; `out` must have `out_len`
/// writable bytes or be NULL when `out_len` is zero.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_entry_copy_bytes(
    entry: *const SidereonExactCacheEntry,
    component: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_entry_copy_bytes";
    clear_outputs!([out_written, out_required; out => out_len], [entry]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let component = match cache_component_from_c(FN_NAME, component) {
            Ok(component) => component,
            Err(status) => return status,
        };
        let entry = match require_ref(entry, FN_NAME, "entry") {
            Ok(entry) => entry,
            Err(status) => return status,
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            entry_component_bytes(entry, component),
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Copy one filesystem path from a verified cache entry as UTF-8 bytes.
///
/// Uses the standard variable-length output contract; output is not
/// null-terminated.
///
/// Safety: pointer requirements match `sidereon_exact_cache_entry_copy_bytes`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_entry_copy_path(
    entry: *const SidereonExactCacheEntry,
    component: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_entry_copy_path";
    clear_outputs!([out_written, out_required; out => out_len], [entry]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let component = match cache_component_from_c(FN_NAME, component) {
            Ok(component) => component,
            Err(status) => return status,
        };
        let entry = match require_ref(entry, FN_NAME, "entry") {
            Ok(entry) => entry,
            Err(status) => return status,
        };
        let path = entry_component_path(entry, component);
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            &path,
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Copy the immutable 32-character transaction identifier from a verified
/// cache entry.
///
/// Uses the standard variable-length output contract; output is not
/// null-terminated.
///
/// Safety: pointer requirements match `sidereon_exact_cache_entry_copy_bytes`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_entry_copy_id(
    entry: *const SidereonExactCacheEntry,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN_NAME: &str = "sidereon_exact_cache_entry_copy_id";
    clear_outputs!([out_written, out_required; out => out_len], [entry]);
    ffi_boundary(FN_NAME, SidereonStatus::Panic, || {
        if let Err(status) = init_copy_counts(FN_NAME, out_written, out_required) {
            return status;
        }
        let entry = match require_ref(entry, FN_NAME, "entry") {
            Ok(entry) => entry,
            Err(status) => return status,
        };
        match copy_prefix_to_c(
            FN_NAME,
            "out",
            entry.entry.entry_id.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ) {
            Ok(()) => SidereonStatus::Ok,
            Err(status) => status,
        }
    })
}

/// Release an exact-cache entry handle. NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_entry_free(entry: *mut SidereonExactCacheEntry) {
    free_boxed(entry);
}

/// Release an exact-cache handle and its cross-process lock. NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_cache_free(cache: *mut SidereonExactCache) {
    free_boxed(cache);
}

/// CelesTrak GP output format selector.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SidereonCelestrakGpFormat {
    /// Three-line TLE with an unprefixed name.
    Tle = 0,
    /// Three-line TLE with a prefixed name.
    ThreeLine = 1,
    /// Two-line TLE.
    TwoLine = 2,
    /// CCSDS XML.
    Xml = 3,
    /// CCSDS KVN.
    Kvn = 4,
    /// Compact JSON.
    Json = 5,
    /// Pretty JSON.
    JsonPretty = 6,
    /// CSV.
    Csv = 7,
}

fn gp_format(value: u32) -> Result<core_data::CelestrakGpFormat, SidereonStatus> {
    use core_data::CelestrakGpFormat as F;
    match value {
        value if value == SidereonCelestrakGpFormat::Tle as u32 => Ok(F::Tle),
        value if value == SidereonCelestrakGpFormat::ThreeLine as u32 => Ok(F::ThreeLine),
        value if value == SidereonCelestrakGpFormat::TwoLine as u32 => Ok(F::TwoLine),
        value if value == SidereonCelestrakGpFormat::Xml as u32 => Ok(F::Xml),
        value if value == SidereonCelestrakGpFormat::Kvn as u32 => Ok(F::Kvn),
        value if value == SidereonCelestrakGpFormat::Json as u32 => Ok(F::Json),
        value if value == SidereonCelestrakGpFormat::JsonPretty as u32 => Ok(F::JsonPretty),
        value if value == SidereonCelestrakGpFormat::Csv as u32 => Ok(F::Csv),
        _ => {
            set_last_error(format!("invalid CelesTrak GP format: {value}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

/// Copy the CelesTrak GP source entry as JSON, including protocol, host and URL.
/// Output uses the variable-length byte buffer contract.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; both count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_source_entry(
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary(
        "sidereon_celestrak_gp_source_entry",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_celestrak_gp_source_entry",
                out_written,
                out_required
            ));
            let entry = core_data::celestrak_gp_source_entry();
            let value = serde_json::json!({"protocol":entry.protocol.as_str(), "host":entry.host, "root_url":entry.root_url}).to_string();
            c_try!(copy_prefix_to_c(
                "sidereon_celestrak_gp_source_entry",
                "out",
                value.as_bytes(),
                out,
                out_len,
                out_written,
                out_required
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy the NAVCEN source entry as JSON, including protocol, host and URL.
/// Output uses the variable-length byte buffer contract.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; both count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_navcen_source_entry(
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary(
        "sidereon_navcen_source_entry",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_navcen_source_entry",
                out_written,
                out_required
            ));
            let entry = core_data::navcen_source_entry();
            let value = serde_json::json!({"protocol":entry.protocol.as_str(), "host":entry.host, "root_url":entry.root_url}).to_string();
            c_try!(copy_prefix_to_c(
                "sidereon_navcen_source_entry",
                "out",
                value.as_bytes(),
                out,
                out_len,
                out_written,
                out_required
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy NAVCEN's constellation URL as bytes using the variable-length contract.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; both count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_navcen_constellation_url(
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary(
        "sidereon_navcen_constellation_url",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_navcen_constellation_url",
                out_written,
                out_required
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_navcen_constellation_url",
                "out",
                core_data::navcen_constellation_url().as_bytes(),
                out,
                out_len,
                out_written,
                out_required
            ));
            SidereonStatus::Ok
        },
    )
}

/// Text selector for sidereon_celestrak_gp_url. Catalog numbers and special
/// data sets use their dedicated URL functions.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SidereonCelestrakGpQueryKind {
    /// Group name.
    Group = 0,
    /// International launch designator.
    InternationalDesignator = 2,
    /// Partial object name.
    Name = 3,
}

/// CelesTrak GP special data set.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SidereonCelestrakGpSpecial {
    /// GEO protected zone.
    Gpz = 0,
    /// Extended GEO protected zone.
    GpzPlus = 1,
    /// Potential decays.
    Decaying = 2,
}

/// Build a CelesTrak GP URL for a group, international designator, or name.
///
/// Safety: value points to value_len readable bytes; out points to out_len
/// writable bytes or is NULL for zero; count pointers are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_url(
    kind: u32,
    value: *const u8,
    value_len: usize,
    format: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_url";
    clear_outputs!([out_written, out_required; out => out_len], [value => value_len]);
    engine_error_operation_boundary(NAME, SidereonStatus::Panic, || {
        if !value.is_null() && value_len != 0 {
            let input = c_try!(super::checked_output_range(
                NAME,
                value.cast_mut(),
                value_len,
                "value"
            ));
            if !out_written.is_null() {
                let written = c_try!(super::checked_output_range(
                    NAME,
                    out_written,
                    1,
                    "out_written"
                ));
                c_try!(super::reject_overlapping_outputs(
                    NAME,
                    input,
                    written,
                    "value",
                    "out_written"
                ));
            }
            if !out_required.is_null() {
                let required = c_try!(super::checked_output_range(
                    NAME,
                    out_required,
                    1,
                    "out_required"
                ));
                c_try!(super::reject_overlapping_outputs(
                    NAME,
                    input,
                    required,
                    "value",
                    "out_required"
                ));
            }
        }
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let format = c_try!(gp_format(format));
        let bytes = c_try!(require_slice(value, value_len, NAME, "value"));
        let value = match std::str::from_utf8(bytes) {
            Ok(value) => value,
            Err(_) => {
                set_last_error(format!("{NAME}: value is not valid UTF-8"));
                return SidereonStatus::InvalidToken;
            }
        };
        use core_data::CelestrakGpQuery as Q;
        let query = match kind {
            value_kind if value_kind == SidereonCelestrakGpQueryKind::Group as u32 => {
                Q::Group(value)
            }
            value_kind
                if value_kind == SidereonCelestrakGpQueryKind::InternationalDesignator as u32 =>
            {
                Q::InternationalDesignator(value)
            }
            value_kind if value_kind == SidereonCelestrakGpQueryKind::Name as u32 => Q::Name(value),
            _ => {
                set_last_error(format!("{NAME}: invalid text query kind {kind}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        let url = match core_data::celestrak_gp_url(query, format) {
            Ok(url) => url,
            Err(error) => return map_catalog_error(NAME, error),
        };
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            url.as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Build a CelesTrak GP URL for a catalog number.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; count pointers are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_catalog_number_url(
    number: u64,
    format: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_catalog_number_url";
    clear_outputs!([out_written, out_required; out => out_len], []);
    engine_error_operation_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let format = c_try!(gp_format(format));
        let number = match u32::try_from(number) {
            Ok(number) => number,
            Err(_) => {
                let Err(DataCatalogError::InvalidCelestrakGpSelector { selector, .. }) =
                    core_data::celestrak_gp_url(
                        core_data::CelestrakGpQuery::CatalogNumber(0),
                        format,
                    )
                else {
                    unreachable!("core accepted catalog number zero")
                };
                return map_catalog_error(
                    NAME,
                    DataCatalogError::InvalidCelestrakGpSelector {
                        selector,
                        value: number.to_string(),
                    },
                );
            }
        };
        let url = match core_data::celestrak_gp_url(
            core_data::CelestrakGpQuery::CatalogNumber(number),
            format,
        ) {
            Ok(url) => url,
            Err(error) => return map_catalog_error(NAME, error),
        };
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            url.as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Build a CelesTrak GP URL for a special data set.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; count pointers are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_special_url(
    special: u32,
    format: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_special_url";
    clear_outputs!([out_written, out_required; out => out_len], []);
    engine_error_operation_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let format = c_try!(gp_format(format));
        use core_data::CelestrakGpSpecial as S;
        let special = match special {
            value if value == SidereonCelestrakGpSpecial::Gpz as u32 => S::Gpz,
            value if value == SidereonCelestrakGpSpecial::GpzPlus as u32 => S::GpzPlus,
            value if value == SidereonCelestrakGpSpecial::Decaying as u32 => S::Decaying,
            _ => {
                return map_catalog_error(
                    NAME,
                    DataCatalogError::InvalidCelestrakGpSelector {
                        selector: "SPECIAL",
                        value: special.to_string(),
                    },
                );
            }
        };
        let url = match core_data::celestrak_gp_url(
            core_data::CelestrakGpQuery::Special(special),
            format,
        ) {
            Ok(url) => url,
            Err(error) => return map_catalog_error(NAME, error),
        };
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            url.as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Parsed CelesTrak GP response, released with sidereon_celestrak_gp_response_free.
pub struct SidereonCelestrakGpResponse {
    inner: core_data::CelestrakGpResponse,
}

/// Parse a CelesTrak GP response in the selected format.
///
/// Safety: data points to len readable bytes and out points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_parse_celestrak_gp_response(
    data: *const u8,
    len: usize,
    format: u32,
    out: *mut *mut SidereonCelestrakGpResponse,
) -> SidereonStatus {
    const NAME: &str = "sidereon_parse_celestrak_gp_response";
    engine_error_operation_boundary(NAME, SidereonStatus::Panic, || {
        let out_range = c_try!(super::checked_output_range(NAME, out, 1, "out"));
        if !data.is_null() && len != 0 {
            let data_range = c_try!(super::checked_output_range(
                NAME,
                data.cast_mut(),
                len,
                "data"
            ));
            c_try!(super::reject_overlapping_outputs(
                NAME, out_range, data_range, "out", "data"
            ));
        }
        let out = c_try!(require_out(out, NAME, "out"));
        *out = ptr::null_mut();
        let data = c_try!(require_slice(data, len, NAME, "data"));
        let format = c_try!(gp_format(format));
        match core_data::parse_celestrak_gp_response(data, format) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonCelestrakGpResponse { inner });
                SidereonStatus::Ok
            }
            Err(error) => map_catalog_error(NAME, error),
        }
    })
}

/// Free a parsed CelesTrak GP response. NULL is accepted.
///
/// Safety: response is NULL or a handle returned by the GP parser, freed once.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_response_free(
    response: *mut SidereonCelestrakGpResponse,
) {
    ffi_boundary("sidereon_celestrak_gp_response_free", (), || {
        free_boxed(response);
    });
}

/// Return accepted and rejected record counts.
///
/// Safety: response is live and both outputs point to distinct writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_response_counts(
    response: *const SidereonCelestrakGpResponse,
    records: *mut usize,
    rejected: *mut usize,
) -> SidereonStatus {
    clear_outputs!([records, rejected], [response]);
    ffi_boundary(
        "sidereon_celestrak_gp_response_counts",
        SidereonStatus::Panic,
        || {
            let records_range = c_try!(super::checked_output_range(
                "sidereon_celestrak_gp_response_counts",
                records,
                1,
                "records"
            ));
            let rejected_range = c_try!(super::checked_output_range(
                "sidereon_celestrak_gp_response_counts",
                rejected,
                1,
                "rejected"
            ));
            c_try!(super::reject_overlapping_outputs(
                "sidereon_celestrak_gp_response_counts",
                records_range,
                rejected_range,
                "records",
                "rejected"
            ));
            let records = c_try!(require_out(
                records,
                "sidereon_celestrak_gp_response_counts",
                "records"
            ));
            let rejected = c_try!(require_out(
                rejected,
                "sidereon_celestrak_gp_response_counts",
                "rejected"
            ));
            c_try!(super::reject_output_overlaps_handle(
                "sidereon_celestrak_gp_response_counts",
                records,
                "records",
                response,
                "response"
            ));
            c_try!(super::reject_output_overlaps_handle(
                "sidereon_celestrak_gp_response_counts",
                rejected,
                "rejected",
                response,
                "response"
            ));
            let response = c_try!(require_ref(
                response,
                "sidereon_celestrak_gp_response_counts",
                "response"
            ));
            *records = response.inner.records.len();
            *rejected = response.inner.rejected.len();
            SidereonStatus::Ok
        },
    )
}

/// Compare parsed GP responses by core value.
///
/// Safety: both responses are live and out points to writable bool storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_response_equal(
    left: *const SidereonCelestrakGpResponse,
    right: *const SidereonCelestrakGpResponse,
    out: *mut bool,
) -> SidereonStatus {
    clear_outputs!([out], [left, right]);
    ffi_boundary(
        "sidereon_celestrak_gp_response_equal",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_celestrak_gp_response_equal",
                "out"
            ));
            c_try!(super::reject_output_overlaps_handle(
                "sidereon_celestrak_gp_response_equal",
                out,
                "out",
                left,
                "left"
            ));
            c_try!(super::reject_output_overlaps_handle(
                "sidereon_celestrak_gp_response_equal",
                out,
                "out",
                right,
                "right"
            ));
            let left = c_try!(require_ref(
                left,
                "sidereon_celestrak_gp_response_equal",
                "left"
            ));
            let right = c_try!(require_ref(
                right,
                "sidereon_celestrak_gp_response_equal",
                "right"
            ));
            *out = left.inner == right.inner;
            SidereonStatus::Ok
        },
    )
}

/// Copy the exact source bytes of an accepted or rejected GP record. Set
/// rejected to select the rejected-record list. Output is not null-terminated.
///
/// Safety: response is live; output points to out_len writable bytes or NULL for
/// zero; count pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_response_raw(
    response: *const SidereonCelestrakGpResponse,
    rejected: bool,
    index: usize,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_response_raw";
    clear_outputs!([out_written, out_required; out => out_len], [response]);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_outputs_overlapping_handle(
            NAME,
            &[
                (out.cast(), 1, out_len, "out"),
                (
                    out_written.cast(),
                    std::mem::size_of::<usize>(),
                    1,
                    "out_written"
                ),
                (
                    out_required.cast(),
                    std::mem::size_of::<usize>(),
                    1,
                    "out_required"
                )
            ],
            response,
            "response"
        ));
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let response = c_try!(require_ref(response, NAME, "response"));
        let raw = if rejected {
            response.inner.rejected.get(index).map(|r| &r.raw)
        } else {
            response.inner.records.get(index).map(|r| &r.raw)
        };
        let Some(raw) = raw else {
            set_last_error(format!("{NAME}: record index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            raw.as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Convert an accepted GP record to a newly owned OMM.
///
/// Safety: response is live and out points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_record_to_omm(
    response: *const SidereonCelestrakGpResponse,
    index: usize,
    out: *mut *mut crate::omm::SidereonOmm,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_record_to_omm";
    engine_error_operation_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", response, "response"
        ));
        let out = c_try!(require_out(out, NAME, "out"));
        *out = ptr::null_mut();
        let response = c_try!(require_ref(response, NAME, "response"));
        let Some(record) = response.inner.records.get(index) else {
            set_last_error(format!("{NAME}: record index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        match record.to_omm() {
            Ok(inner) => {
                write_boxed_handle(out, crate::omm::SidereonOmm { inner });
                SidereonStatus::Ok
            }
            Err(error) => {
                use core_data::CelestrakGpRecordError as E;
                let (kind, cause) = match &error {
                    E::Tle(e) => ("tle", crate::engine_error::tle_error_value(e)),
                    E::Omm(e) => ("omm", crate::engine_error::omm_error_value(e)),
                };
                record_engine_error(
                    SidereonEngineErrorFamily::Catalog,
                    NAME,
                    serde_json::json!({"kind": kind, "fields": {"cause": cause}}),
                );
                set_last_error(format!("{NAME}: {error:?}"));
                SidereonStatus::InvalidArgument
            }
        }
    })
}

/// Copy GP record metadata as JSON. Rejections include a typed reason and its
/// complete fields; accepted records include their native payload kind.
///
/// Safety: response is live; out points to out_len writable bytes or NULL for
/// zero; count pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_response_record_json(
    response: *const SidereonCelestrakGpResponse,
    rejected: bool,
    index: usize,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_response_record_json";
    clear_outputs!([out_written, out_required; out => out_len], [response]);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_outputs_overlapping_handle(
            NAME,
            &[
                (out.cast(), 1, out_len, "out"),
                (
                    out_written.cast(),
                    std::mem::size_of::<usize>(),
                    1,
                    "out_written"
                ),
                (
                    out_required.cast(),
                    std::mem::size_of::<usize>(),
                    1,
                    "out_required"
                )
            ],
            response,
            "response"
        ));
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let response = c_try!(require_ref(response, NAME, "response"));
        let value = if rejected {
            let Some(r) = response.inner.rejected.get(index) else {
                set_last_error(format!("{NAME}: record index {index} out of range"));
                return SidereonStatus::InvalidArgument;
            };
            use core_data::{CelestrakGpRejectionReason as R, CelestrakGpStructuralError as S};
            let reason = match &r.reason {
                R::Tle(e) => {
                    serde_json::json!({"kind":"tle", "cause":crate::engine_error::tle_error_value(e)})
                }
                R::Omm(e) => {
                    serde_json::json!({"kind":"omm", "cause":crate::engine_error::omm_error_value(e)})
                }
                R::Structural(e) => match e {
                    S::UnexpectedContent => serde_json::json!({"kind":"unexpected_content"}),
                    S::IncompleteRecord => serde_json::json!({"kind":"incomplete_record"}),
                    S::InvalidTleStructure => serde_json::json!({"kind":"invalid_tle_structure"}),
                    S::InvalidElementSet(e) => {
                        serde_json::json!({"kind":"invalid_element_set", "cause":crate::tle::sgp4_error_value(e)})
                    }
                },
            };
            serde_json::json!({"record_index":r.record_index, "line_number":r.line_number, "reason":reason})
        } else {
            let Some(r) = response.inner.records.get(index) else {
                set_last_error(format!("{NAME}: record index {index} out of range"));
                return SidereonStatus::InvalidArgument;
            };
            let payload = match &r.payload {
                core_data::CelestrakGpPayload::Tle(t) => {
                    use sidereon_core::astro::tle::ChecksumWarningKind as K;
                    let warnings: Vec<_> = t.checksum_warnings.iter().map(|w| {
                        let kind = match w.kind { K::Mismatch { expected } => serde_json::json!({"kind":"mismatch", "expected": expected}), K::NotDigit { found } => serde_json::json!({"kind":"not_digit", "found":found.to_string()}), K::Missing => serde_json::json!({"kind":"missing"}) };
                        serde_json::json!({"line_label":w.line_label, "computed":w.computed, "detail":kind})
                    }).collect();
                    serde_json::json!({"kind":"tle", "line1":t.line1, "line2":t.line2, "mean_motion_double_dot_text":t.elements.mean_motion_double_dot_text, "bstar_text":t.elements.bstar_text, "checksum_warnings":warnings})
                }
                core_data::CelestrakGpPayload::Omm(_) => serde_json::json!({"kind":"omm"}),
            };
            serde_json::json!({"record_index":r.record_index, "line_number":r.line_number, "object_name":r.object_name, "payload":payload})
        };
        let bytes = value.to_string();
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            bytes.as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy the native TLE payload into a newly owned TLE handle. OMM records are
/// refused; use sidereon_celestrak_gp_record_to_omm for either payload kind.
/// opsmode and policy use SidereonTleOpsMode and SidereonTlePolicy values.
///
/// Safety: response is live and out points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_record_tle(
    response: *const SidereonCelestrakGpResponse,
    index: usize,
    opsmode: u32,
    policy: u32,
    out: *mut *mut crate::tle::SidereonTle,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_record_tle";
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", response, "response"
        ));
        let out = c_try!(require_out(out, NAME, "out"));
        *out = ptr::null_mut();
        let response = c_try!(require_ref(response, NAME, "response"));
        let Some(record) = response.inner.records.get(index) else {
            set_last_error(format!("{NAME}: record index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let core_data::CelestrakGpPayload::Tle(record) = &record.payload else {
            set_last_error(format!("{NAME}: payload is not TLE"));
            return SidereonStatus::InvalidArgument;
        };
        let mode = c_try!(super::tle_ops_mode_from_c(NAME, opsmode));
        let policy = c_try!(crate::tle::tle_policy_from_c(NAME, policy));
        let parsed = match sidereon_core::astro::tle::parse_with_policy(
            &record.line1,
            &record.line2,
            policy,
        ) {
            Ok(value) => value,
            Err(error) => {
                record_engine_error(
                    SidereonEngineErrorFamily::Catalog,
                    NAME,
                    serde_json::json!({"kind":"tle", "fields":{"cause":crate::engine_error::tle_error_value(&error)}}),
                );
                set_last_error(format!("{NAME}: {error}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        let satellite = match sidereon_core::astro::sgp4::Satellite::from_tle_with_policy(
            &record.line1,
            &record.line2,
            mode,
            policy,
        ) {
            Ok((value, _)) => value,
            Err(error) => return crate::tle::map_sgp4_error(NAME, error),
        };
        write_boxed_handle(
            out,
            crate::tle::SidereonTle {
                id: parsed.elements.catalog_number.clone(),
                elements: Some(parsed.elements),
                satellite,
                checksum_warnings: parsed.checksum_warnings,
            },
        );
        SidereonStatus::Ok
    })
}

/// Copy the CelesTrak group for a GNSS constellation as bytes.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_group(
    system: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_group";
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let system = c_try!(super::gnss_system_from_c_code(NAME, "system", system));
        let group = sidereon_core::constellation::celestrak_group(system);
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            group.as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Build the CelesTrak GP URL for a GNSS constellation and format.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_constellation_url(
    system: u32,
    format: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_constellation_url";
    clear_outputs!([out_written, out_required; out => out_len], []);
    engine_error_operation_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let system = c_try!(super::gnss_system_from_c_code(NAME, "system", system));
        let format = c_try!(gp_format(format));
        let url = match core_data::celestrak_constellation_url(system, format) {
            Ok(value) => value,
            Err(error) => return map_catalog_error(NAME, error),
        };
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            url.as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Convert an accepted GP record directly to SGP4 elements.
///
/// Safety: response is live and out points to writable element-set storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_record_to_element_set(
    response: *const SidereonCelestrakGpResponse,
    index: usize,
    out: *mut crate::omm::SidereonOmmElementSet,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_record_to_element_set";
    clear_outputs!([out], [response]);
    engine_error_operation_boundary(NAME, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, NAME, "out"));
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", response, "response"
        ));
        let response = c_try!(require_ref(response, NAME, "response"));
        let Some(record) = response.inner.records.get(index) else {
            set_last_error(format!("{NAME}: record index {index} out of range"));
            return SidereonStatus::InvalidArgument;
        };
        match record.to_element_set() {
            Ok(elements) => {
                *out = crate::omm::omm_element_set_to_c(&elements);
                SidereonStatus::Ok
            }
            Err(error) => {
                use core_data::CelestrakGpRecordError as E;
                let (kind, cause) = match &error {
                    E::Tle(e) => ("tle", crate::engine_error::tle_error_value(e)),
                    E::Omm(e) => ("omm", crate::engine_error::omm_error_value(e)),
                };
                record_engine_error(
                    SidereonEngineErrorFamily::Catalog,
                    NAME,
                    serde_json::json!({"kind":kind,"fields":{"cause":cause}}),
                );
                set_last_error(format!("{NAME}: {error:?}"));
                SidereonStatus::InvalidArgument
            }
        }
    })
}

/// Copy the catalog's allow-listed hosts as a JSON array of strings.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_allowed_hosts(
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_data_allowed_hosts";
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let json = match serde_json::to_vec(core_data::allowed_hosts()) {
            Ok(value) => value,
            Err(error) => return map_generic_error(NAME, error),
        };
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            &json,
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy the exact wire value of a CelesTrak GP format selector.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_format_as_str(
    format: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_format_as_str";
    clear_outputs!([out_written, out_required; out => out_len], []);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(NAME, out_written, out_required));
        let format = c_try!(gp_format(format));
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            format.as_str().as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy the exact wire value of a CelesTrak GP special selector.
///
/// Safety: out points to out_len writable bytes or is NULL for zero; count
/// pointers point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_special_as_str(
    special: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_special_as_str";
    clear_outputs!([out_written, out_required; out => out_len], []);
    engine_error_operation_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(NAME, out_written, out_required));
        use core_data::CelestrakGpSpecial as S;
        let special = match special {
            value if value == SidereonCelestrakGpSpecial::Gpz as u32 => S::Gpz,
            value if value == SidereonCelestrakGpSpecial::GpzPlus as u32 => S::GpzPlus,
            value if value == SidereonCelestrakGpSpecial::Decaying as u32 => S::Decaying,
            _ => {
                return map_catalog_error(
                    NAME,
                    DataCatalogError::InvalidCelestrakGpSelector {
                        selector: "SPECIAL",
                        value: special.to_string(),
                    },
                );
            }
        };
        c_try!(copy_prefix_to_c(
            NAME,
            "out",
            special.as_str().as_bytes(),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Compare accepted or rejected GP records by core value.
///
/// Safety: both responses are live and out points to writable bool storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_record_equal(
    left: *const SidereonCelestrakGpResponse,
    right: *const SidereonCelestrakGpResponse,
    rejected: bool,
    left_index: usize,
    right_index: usize,
    out: *mut bool,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_record_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", left, "left"
        ));
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", right, "right"
        ));
        let out = c_try!(require_out(out, NAME, "out"));
        let left = c_try!(require_ref(left, NAME, "left"));
        let right = c_try!(require_ref(right, NAME, "right"));
        let equal = if rejected {
            left.inner
                .rejected
                .get(left_index)
                .zip(right.inner.rejected.get(right_index))
                .map(|(a, b)| a == b)
        } else {
            left.inner
                .records
                .get(left_index)
                .zip(right.inner.records.get(right_index))
                .map(|(a, b)| a == b)
        };
        let Some(equal) = equal else {
            set_last_error(format!("{NAME}: record index out of range"));
            return SidereonStatus::InvalidArgument;
        };
        *out = equal;
        SidereonStatus::Ok
    })
}

/// Compare native GP payloads using core value equality.
///
/// Safety: both responses are live and out points to writable bool storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_payload_equal(
    left: *const SidereonCelestrakGpResponse,
    right: *const SidereonCelestrakGpResponse,
    left_index: usize,
    right_index: usize,
    out: *mut bool,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_payload_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", left, "left"
        ));
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", right, "right"
        ));
        let out = c_try!(require_out(out, NAME, "out"));
        let left = c_try!(require_ref(left, NAME, "left"));
        let right = c_try!(require_ref(right, NAME, "right"));
        let Some((left, right)) = left
            .inner
            .records
            .get(left_index)
            .zip(right.inner.records.get(right_index))
        else {
            set_last_error(format!("{NAME}: record index out of range"));
            return SidereonStatus::InvalidArgument;
        };
        *out = left.payload == right.payload;
        SidereonStatus::Ok
    })
}

/// Compare native TLE records using core value equality. Both payloads must be TLE.
///
/// Safety: both responses are live and out points to writable bool storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_tle_record_equal(
    left: *const SidereonCelestrakGpResponse,
    right: *const SidereonCelestrakGpResponse,
    left_index: usize,
    right_index: usize,
    out: *mut bool,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_tle_record_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", left, "left"
        ));
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", right, "right"
        ));
        let out = c_try!(require_out(out, NAME, "out"));
        let left = c_try!(require_ref(left, NAME, "left"));
        let right = c_try!(require_ref(right, NAME, "right"));
        let Some((left, right)) = left
            .inner
            .records
            .get(left_index)
            .zip(right.inner.records.get(right_index))
        else {
            set_last_error(format!("{NAME}: record index out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let (core_data::CelestrakGpPayload::Tle(left), core_data::CelestrakGpPayload::Tle(right)) =
            (&left.payload, &right.payload)
        else {
            set_last_error(format!("{NAME}: payload is not TLE"));
            return SidereonStatus::InvalidArgument;
        };
        *out = left == right;
        SidereonStatus::Ok
    })
}

/// Compare rejection reasons using core value equality.
///
/// Safety: both responses are live and out points to writable bool storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_rejection_reason_equal(
    left: *const SidereonCelestrakGpResponse,
    right: *const SidereonCelestrakGpResponse,
    left_index: usize,
    right_index: usize,
    out: *mut bool,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_rejection_reason_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", left, "left"
        ));
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", right, "right"
        ));
        let out = c_try!(require_out(out, NAME, "out"));
        let left = c_try!(require_ref(left, NAME, "left"));
        let right = c_try!(require_ref(right, NAME, "right"));
        let Some((left, right)) = left
            .inner
            .rejected
            .get(left_index)
            .zip(right.inner.rejected.get(right_index))
        else {
            set_last_error(format!("{NAME}: record index out of range"));
            return SidereonStatus::InvalidArgument;
        };
        *out = left.reason == right.reason;
        SidereonStatus::Ok
    })
}

/// Compare structural rejection errors using core value equality. Both reasons
/// must be structural rejections.
///
/// Safety: both responses are live and out points to writable bool storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_celestrak_gp_structural_error_equal(
    left: *const SidereonCelestrakGpResponse,
    right: *const SidereonCelestrakGpResponse,
    left_index: usize,
    right_index: usize,
    out: *mut bool,
) -> SidereonStatus {
    const NAME: &str = "sidereon_celestrak_gp_structural_error_equal";
    clear_outputs!([out], [left, right]);
    ffi_boundary(NAME, SidereonStatus::Panic, || {
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", left, "left"
        ));
        c_try!(super::reject_output_overlaps_handle(
            NAME, out, "out", right, "right"
        ));
        let out = c_try!(require_out(out, NAME, "out"));
        let left = c_try!(require_ref(left, NAME, "left"));
        let right = c_try!(require_ref(right, NAME, "right"));
        let Some((left, right)) = left
            .inner
            .rejected
            .get(left_index)
            .zip(right.inner.rejected.get(right_index))
        else {
            set_last_error(format!("{NAME}: record index out of range"));
            return SidereonStatus::InvalidArgument;
        };
        let (
            core_data::CelestrakGpRejectionReason::Structural(left),
            core_data::CelestrakGpRejectionReason::Structural(right),
        ) = (&left.reason, &right.reason)
        else {
            set_last_error(format!("{NAME}: reason is not structural"));
            return SidereonStatus::InvalidArgument;
        };
        *out = left == right;
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use std::ffi::{CStr, CString};
    use std::fs;
    use std::mem::MaybeUninit;
    use std::ptr;
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;
    use crate::engine_error::{
        clear_engine_error, sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
        SidereonEngineErrorFamily, SidereonEngineErrorInfo,
    };

    fn get_last_engine_error_two_pass() -> (SidereonEngineErrorInfo, String) {
        unsafe {
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            let status = sidereon_last_engine_error_info(&mut info);
            assert_eq!(status, SidereonStatus::Ok);

            let mut written = 0usize;
            let mut required = 0usize;
            let status =
                sidereon_last_engine_error_payload(ptr::null_mut(), 0, &mut written, &mut required);
            assert_eq!(status, SidereonStatus::Ok);
            assert_eq!(written, 0);
            assert_eq!(required, info.payload_len);

            if required == 0 {
                return (info, String::new());
            }

            let mut buf = vec![0u8; required];
            let status = sidereon_last_engine_error_payload(
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
                &mut required,
            );
            assert_eq!(status, SidereonStatus::Ok);
            assert_eq!(written, required);
            let payload = String::from_utf8(buf).expect("valid utf-8 payload");
            (info, payload)
        }
    }

    fn exact_cache_test_identity() -> SidereonProductIdentity {
        let center = CString::new("cod").unwrap();
        let mut identity = MaybeUninit::<SidereonProductIdentity>::uninit();
        assert_eq!(
            unsafe {
                sidereon_data_product_identity(
                    center.as_ptr(),
                    SidereonProductFamily::Sp3 as u32,
                    2026,
                    7,
                    12,
                    ptr::null(),
                    ptr::null(),
                    identity.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        unsafe { identity.assume_init() }
    }

    fn exact_cache_test_paths(label: &str) -> (std::path::PathBuf, CString) {
        let root = std::env::temp_dir().join(format!(
            "sidereon-c-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let stable = root.join("COD0MGXFIN_20261930000_01D_05M_ORB.SP3");
        let stable_c = CString::new(stable.to_string_lossy().as_bytes()).unwrap();
        (root, stable_c)
    }

    fn identity_fields(identity: &SidereonProductIdentity) -> (u32, u32, u32, String, String) {
        let text = |bytes: &[c_char]| {
            unsafe { CStr::from_ptr(bytes.as_ptr()) }
                .to_str()
                .unwrap()
                .to_owned()
        };
        (
            identity.publisher,
            identity.solution_class,
            identity.campaign,
            text(&identity.analysis_center),
            text(&identity.official_filename),
        )
    }

    #[test]
    fn exact_identity_and_cddis_path_match_the_core() {
        let center = CString::new("cod").unwrap();
        // sidereon-core's own identity, cache key and CDDIS location for the
        // same request.
        let core_product = unsafe {
            product_spec(
                "test",
                ProductInputs {
                    center: center.as_ptr(),
                    family: SidereonProductFamily::Sp3 as u32,
                    year: 2026,
                    month: 7,
                    day: 12,
                    sample: ptr::null(),
                    issue: ptr::null(),
                },
            )
        }
        .expect("product");
        let core_identity = core_product.identity().expect("core identity");
        let expected_identity = identity_to_c("test", &core_identity).expect("identity");
        let core_key = core_identity.key().expect("core key");
        let core_location = core_product
            .distribution_location(DistributionSource::NasaCddis)
            .expect("core location");

        let mut identity = MaybeUninit::<SidereonProductIdentity>::uninit();
        let status = unsafe {
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                7,
                12,
                ptr::null(),
                ptr::null(),
                identity.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let identity = unsafe { identity.assume_init() };
        assert_eq!(
            identity_fields(&identity),
            identity_fields(&expected_identity)
        );
        let mut key_required = 0;
        let mut key_written = 0;
        assert_eq!(
            unsafe {
                sidereon_data_product_identity_cache_key(
                    &identity,
                    ptr::null_mut(),
                    0,
                    &mut key_written,
                    &mut key_required,
                )
            },
            SidereonStatus::Ok
        );
        let mut key = vec![0; key_required];
        assert_eq!(
            unsafe {
                sidereon_data_product_identity_cache_key(
                    &identity,
                    key.as_mut_ptr(),
                    key.len(),
                    &mut key_written,
                    &mut key_required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(&key[..key_written], core_key.as_bytes());

        let mut location = MaybeUninit::<SidereonDistributionLocation>::uninit();
        let status = unsafe {
            sidereon_data_distribution_location(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                7,
                12,
                ptr::null(),
                ptr::null(),
                SidereonDistributionSource::NasaCddis as u32,
                location.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let location = unsafe { location.assume_init() };
        assert_eq!(
            location.compression,
            compression_from_core(core_location.compression)
        );
        assert_eq!(
            unsafe { CStr::from_ptr(location.original_url.as_ptr()) }
                .to_str()
                .unwrap(),
            core_location.original_url.as_deref().expect("CDDIS URL")
        );
    }

    #[test]
    fn c_exact_cache_owns_lock_and_returns_verified_bytes() {
        let center = CString::new("cod").unwrap();
        let mut identity = MaybeUninit::<SidereonProductIdentity>::uninit();
        assert_eq!(
            unsafe {
                sidereon_data_product_identity(
                    center.as_ptr(),
                    SidereonProductFamily::Sp3 as u32,
                    2026,
                    7,
                    12,
                    ptr::null(),
                    ptr::null(),
                    identity.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        let identity = unsafe { identity.assume_init() };
        let root = std::env::temp_dir().join(format!(
            "sidereon-c-exact-cache-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let stable = root.join("COD0MGXFIN_20261930000_01D_05M_ORB.SP3");
        let stable_c = CString::new(stable.to_string_lossy().as_bytes()).unwrap();
        let mut cache = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    1_000,
                    &mut cache,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!cache.is_null());

        let mut blocked = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    0,
                    &mut blocked,
                )
            },
            SidereonStatus::Timeout
        );
        assert!(blocked.is_null());

        let product = b"validated product";
        let archive = b"archive";
        let provenance = b"{\"identity\":\"exact\"}";
        let mut published = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_publish(
                    cache,
                    product.as_ptr(),
                    product.len(),
                    archive.as_ptr(),
                    archive.len(),
                    provenance.as_ptr(),
                    provenance.len(),
                    &mut published,
                )
            },
            SidereonStatus::Ok
        );

        let mut required = 0;
        let mut written = 0;
        assert_eq!(
            unsafe {
                sidereon_exact_cache_entry_copy_bytes(
                    published,
                    SidereonExactCacheComponent::Product as u32,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let mut copied = vec![0; required];
        assert_eq!(
            unsafe {
                sidereon_exact_cache_entry_copy_bytes(
                    published,
                    SidereonExactCacheComponent::Product as u32,
                    copied.as_mut_ptr(),
                    copied.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(&copied[..written], product);

        let mut id = [0_u8; 32];
        assert_eq!(
            unsafe {
                sidereon_exact_cache_entry_copy_id(
                    published,
                    id.as_mut_ptr(),
                    id.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        // The id sidereon-core's exact cache assigned the published entry.
        let core_id = unsafe { &(*published).entry.entry_id };
        assert_eq!(&id[..written], core_id.as_bytes());
        assert_eq!(required, core_id.len());

        let mut hit = false;
        let mut read = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_exact_cache_read(cache, &mut hit, &mut read) },
            SidereonStatus::Ok
        );
        assert!(hit);
        assert!(!read.is_null());
        unsafe {
            sidereon_exact_cache_entry_free(read);
            sidereon_exact_cache_entry_free(published);
            sidereon_exact_cache_free(cache);
        }

        let mut unlocked_hit = false;
        let mut unlocked = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_read_unlocked(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    &mut unlocked_hit,
                    &mut unlocked,
                )
            },
            SidereonStatus::Ok
        );
        assert!(unlocked_hit);
        assert!(!unlocked.is_null());
        unsafe { sidereon_exact_cache_entry_free(unlocked) };

        let mut reopened = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    1_000,
                    &mut reopened,
                )
            },
            SidereonStatus::Ok
        );
        unsafe { sidereon_exact_cache_free(reopened) };
        fs::remove_dir_all(root).unwrap();
    }

    fn begin_flight(
        stable: &CString,
        identity: &SidereonProductIdentity,
        options: &SidereonExactCacheSingleFlightOptions,
        replace_entry: *const c_char,
        replace_unreadable: bool,
    ) -> *mut SidereonExactCacheFlight {
        let mut flight = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_flight_begin(
                    stable.as_ptr(),
                    identity,
                    SidereonDistributionSource::InMemory as u32,
                    options,
                    replace_entry,
                    replace_unreadable,
                    &mut flight,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!flight.is_null());
        flight
    }

    #[allow(clippy::type_complexity)]
    fn poll_flight(
        flight: *mut SidereonExactCacheFlight,
    ) -> (
        SidereonStatus,
        SidereonExactCacheFlightStep,
        *mut SidereonExactCacheEntry,
        *mut SidereonExactCacheOwner,
        u64,
    ) {
        let mut step = SidereonExactCacheFlightStep::Other;
        let mut entry = ptr::null_mut();
        let mut owner = ptr::null_mut();
        let mut wait_ns = u64::MAX;
        let status = unsafe {
            sidereon_exact_cache_flight_poll(
                flight,
                &mut step,
                &mut entry,
                &mut owner,
                &mut wait_ns,
            )
        };
        (status, step, entry, owner, wait_ns)
    }

    unsafe fn publish_flight(
        owner: *mut SidereonExactCacheOwner,
        product: &[u8],
    ) -> *mut SidereonExactCacheEntry {
        let mut entry = ptr::null_mut();
        assert_eq!(
            sidereon_exact_cache_owner_publish(
                owner,
                product.as_ptr(),
                product.len(),
                b"archive".as_ptr(),
                7,
                b"{}".as_ptr(),
                2,
                &mut entry,
            ),
            SidereonStatus::Ok
        );
        entry
    }

    unsafe fn entry_text(
        read: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus,
    ) -> Vec<u8> {
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            read(ptr::null_mut(), 0, &mut written, &mut required),
            SidereonStatus::Ok
        );
        let mut out = vec![0; required];
        assert_eq!(
            read(out.as_mut_ptr(), out.len(), &mut written, &mut required),
            SidereonStatus::Ok
        );
        assert_eq!(written, required);
        out
    }

    #[test]
    fn c_exact_cache_flight_polls_owner_wait_and_hit() {
        use SidereonExactCacheFlightStep as Step;
        let identity = exact_cache_test_identity();
        let (root, stable_c) = exact_cache_test_paths("flight");
        let mut options = MaybeUninit::<SidereonExactCacheSingleFlightOptions>::uninit();
        assert_eq!(
            unsafe { sidereon_exact_cache_single_flight_options_init(options.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let options = unsafe { options.assume_init() };
        let first = begin_flight(&stable_c, &identity, &options, ptr::null(), false);
        let (status, step, entry, owner, wait_ns) = poll_flight(first);
        assert_eq!((status, step), (SidereonStatus::Ok, Step::Owner));
        assert!(entry.is_null() && !owner.is_null());
        assert_eq!(wait_ns, 0);

        // Another caller waits, and with no time left it gets the timeout.
        let second = begin_flight(&stable_c, &identity, &options, ptr::null(), false);
        let (status, step, entry, no_owner, wait_ns) = poll_flight(second);
        assert_eq!((status, step), (SidereonStatus::Ok, Step::Wait));
        assert!(entry.is_null() && no_owner.is_null());
        assert!(wait_ns > 0);
        let mut no_time = options;
        no_time.wait_timeout_ms = 0;
        let third = begin_flight(&stable_c, &identity, &no_time, ptr::null(), false);
        let (status, _, entry, no_owner, wait_ns) = poll_flight(third);
        assert_eq!(status, SidereonStatus::Timeout);
        assert!(entry.is_null() && no_owner.is_null());
        assert_eq!(wait_ns, 0);

        unsafe {
            let published = publish_flight(owner, b"one");
            let id = entry_text(|out, len, written, required| {
                sidereon_exact_cache_entry_copy_id(published, out, len, written, required)
            });
            let id = CString::new(id).unwrap();
            sidereon_exact_cache_entry_free(published);
            sidereon_exact_cache_owner_free(owner);

            let (status, step, entry, no_owner, _) = poll_flight(second);
            assert_eq!((status, step), (SidereonStatus::Ok, Step::Hit));
            assert!(!entry.is_null() && no_owner.is_null());
            sidereon_exact_cache_entry_free(entry);

            // The entry a caller read and refused counts as a miss.
            let again = begin_flight(&stable_c, &identity, &options, id.as_ptr(), false);
            let (status, step, entry, owner, _) = poll_flight(again);
            assert_eq!((status, step), (SidereonStatus::Ok, Step::Owner));
            assert!(entry.is_null() && !owner.is_null());
            sidereon_exact_cache_owner_free(owner);
            for flight in [first, second, third, again] {
                sidereon_exact_cache_flight_free(flight);
            }
            sidereon_exact_cache_flight_free(ptr::null_mut());
        }
        fs::remove_dir_all(root).unwrap();
    }

    fn prune(
        root: &CString,
        options: &SidereonExactCachePruneOptions,
    ) -> (SidereonStatus, *mut SidereonExactCachePruneReport) {
        let mut report = ptr::null_mut();
        let status = unsafe { sidereon_exact_cache_prune(root.as_ptr(), options, &mut report) };
        (status, report)
    }

    #[test]
    fn c_exact_cache_prune_reports_and_retires() {
        let identity = exact_cache_test_identity();
        let source = SidereonDistributionSource::InMemory as u32;
        let (root, _) = exact_cache_test_paths("prune");
        let relpath = unsafe {
            entry_text(|out, len, written, required| {
                sidereon_data_product_cache_relpath(&identity, source, out, len, written, required)
            })
        };
        let relpath = String::from_utf8(relpath).unwrap();
        let stable = CString::new(root.join(&relpath).to_str().unwrap()).unwrap();
        let root_c = CString::new(root.to_str().unwrap()).unwrap();
        let mut cache = ptr::null_mut();
        let mut entry = ptr::null_mut();
        unsafe {
            assert_eq!(
                sidereon_exact_cache_open(stable.as_ptr(), &identity, source, 1_000, &mut cache),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_exact_cache_publish(
                    cache,
                    b"product".as_ptr(),
                    7,
                    b"archive".as_ptr(),
                    7,
                    b"{}".as_ptr(),
                    2,
                    &mut entry,
                ),
                SidereonStatus::Ok
            );
            sidereon_exact_cache_entry_free(entry);
        }

        let mut options = MaybeUninit::<SidereonExactCachePruneOptions>::uninit();
        assert_eq!(
            unsafe { sidereon_exact_cache_prune_options_init(options.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut options = unsafe { options.assume_init() };
        assert!(!options.has_max_age && !options.has_max_total_bytes && !options.dry_run);
        let (status, report) = prune(&root_c, &options);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(report.is_null());

        options.has_max_total_bytes = true;
        options.dry_run = true;
        // The cache handle holds the entry lock.
        let read = |report: *mut SidereonExactCachePruneReport| unsafe {
            let mut summary = SidereonExactCachePruneSummary::default();
            assert_eq!(
                sidereon_exact_cache_prune_report_summary(report, &mut summary),
                SidereonStatus::Ok
            );
            assert_eq!((summary.entries_seen, summary.item_count), (1, 1));
            let mut item = SidereonExactCachePruneItem::default();
            assert_eq!(
                sidereon_exact_cache_prune_report_item(report, 1, &mut item),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                sidereon_exact_cache_prune_report_item(report, 0, &mut item),
                SidereonStatus::Ok
            );
            let path = entry_text(|out, len, written, required| {
                sidereon_exact_cache_prune_report_item_text(
                    report,
                    0,
                    SidereonExactCachePruneText::RelativePath as u32,
                    out,
                    len,
                    written,
                    required,
                )
            });
            sidereon_exact_cache_prune_report_free(report);
            (summary, item, String::from_utf8(path).unwrap())
        };
        let (status, report) = prune(&root_c, &options);
        assert_eq!(status, SidereonStatus::Ok);
        let (summary, item, _) = read(report);
        assert!(summary.dry_run);
        assert_eq!(
            item.action,
            SidereonExactCachePruneAction::SkippedLocked as u32
        );
        assert_eq!(item.reason, SidereonExactCachePruneReason::TotalSize as u32);
        assert_eq!(summary.bytes_over_limit, summary.bytes_before);
        unsafe { sidereon_exact_cache_free(cache) };

        // A dry run states what the prune does, and changes nothing.
        let (_, report) = prune(&root_c, &options);
        let planned = read(report);
        options.dry_run = false;
        let (_, report) = prune(&root_c, &options);
        let done = read(report);
        assert_eq!(planned.1, done.1);
        assert_eq!(done.1.action, SidereonExactCachePruneAction::Retired as u32);
        assert!(done.1.has_committed_at && done.1.committed_at_unix_seconds > 1_700_000_000);
        assert!(done.2.starts_with("products/v1/"), "{}", done.2);
        assert_eq!(done.0.bytes_after, 0);
        assert_eq!(done.0.bytes_retired, done.0.bytes_before);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn c_exact_cache_prune_times_are_milliseconds() {
        let mut options = MaybeUninit::<SidereonExactCachePruneOptions>::uninit();
        assert_eq!(
            unsafe { sidereon_exact_cache_prune_options_init(options.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut options = unsafe { options.assume_init() };
        assert_eq!(options.path_grace_ms, 3_600_000);
        options.path_grace_ms = 1_500;
        options.has_max_age = true;
        options.max_age_ms = 2_500;
        let core = unsafe { prune_options_from_c("test", &options) }.unwrap();
        assert_eq!(core.path_grace, Duration::from_millis(1_500));
        assert_eq!(core.max_age, Some(Duration::from_millis(2_500)));
    }

    #[test]
    fn c_exact_cache_commit_times_round_down() {
        let half = Duration::from_millis(500);
        assert_eq!(system_time_parts(UNIX_EPOCH + half), (0, 500_000_000));
        assert_eq!(system_time_parts(UNIX_EPOCH - half), (-1, 500_000_000));
        assert_eq!(
            system_time_parts(UNIX_EPOCH - Duration::from_secs(2)),
            (-2, 0)
        );
    }

    #[test]
    fn c_exact_cache_single_flight_hit_skips_fetch_stub() {
        let identity = exact_cache_test_identity();
        let (root, stable_c) = exact_cache_test_paths("single-flight-hit");
        let product = b"precommitted validated product";
        let archive = b"precommitted archive";
        let provenance = b"{\"identity\":\"precommitted\"}";

        let mut cache = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    1_000,
                    &mut cache,
                )
            },
            SidereonStatus::Ok
        );
        let mut committed = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_publish(
                    cache,
                    product.as_ptr(),
                    product.len(),
                    archive.as_ptr(),
                    archive.len(),
                    provenance.as_ptr(),
                    provenance.len(),
                    &mut committed,
                )
            },
            SidereonStatus::Ok
        );
        unsafe {
            sidereon_exact_cache_entry_free(committed);
            sidereon_exact_cache_free(cache);
        }

        let mut options = MaybeUninit::<SidereonExactCacheSingleFlightOptions>::uninit();
        assert_eq!(
            unsafe { sidereon_exact_cache_single_flight_options_init(options.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let options = unsafe { options.assume_init() };
        let mut result = SidereonExactCacheOpenResult::Owner;
        let mut entry = ptr::null_mut();
        let mut owner = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open_single_flight(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    &options,
                    &mut result,
                    &mut entry,
                    &mut owner,
                )
            },
            SidereonStatus::Ok
        );
        let mut fetch_stub_calls = 0;
        if result == SidereonExactCacheOpenResult::Owner {
            let fetch_stub = |calls: &mut usize| *calls += 1;
            fetch_stub(&mut fetch_stub_calls);
        }
        assert_eq!(result, SidereonExactCacheOpenResult::Hit);
        assert_eq!(fetch_stub_calls, 0);
        assert!(!entry.is_null());
        assert!(owner.is_null());

        let mut written = 0;
        let mut required = 0;
        let mut copied = vec![0; product.len()];
        assert_eq!(
            unsafe {
                sidereon_exact_cache_entry_copy_bytes(
                    entry,
                    SidereonExactCacheComponent::Product as u32,
                    copied.as_mut_ptr(),
                    copied.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(&copied[..written], product);
        unsafe { sidereon_exact_cache_entry_free(entry) };
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn c_exact_cache_single_flight_owner_publishes_then_opens_as_hit() {
        let identity = exact_cache_test_identity();
        let (root, stable_c) = exact_cache_test_paths("single-flight-owner");
        let options = default_single_flight_options();
        let mut result = SidereonExactCacheOpenResult::Hit;
        let mut entry = ptr::null_mut();
        let mut owner = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open_single_flight(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    &options,
                    &mut result,
                    &mut entry,
                    &mut owner,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(result, SidereonExactCacheOpenResult::Owner);
        assert!(entry.is_null());
        assert!(!owner.is_null());
        assert_eq!(
            unsafe { sidereon_exact_cache_owner_heartbeat(owner) },
            SidereonStatus::Ok
        );

        let product = b"single-flight validated product";
        let archive = b"single-flight archive";
        let provenance = b"{\"identity\":\"single-flight\"}";
        let mut published = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_owner_publish(
                    owner,
                    product.as_ptr(),
                    product.len(),
                    archive.as_ptr(),
                    archive.len(),
                    provenance.as_ptr(),
                    provenance.len(),
                    &mut published,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!published.is_null());
        assert_eq!(
            unsafe { sidereon_exact_cache_owner_heartbeat(owner) },
            SidereonStatus::InvalidArgument
        );
        unsafe {
            sidereon_exact_cache_owner_free(owner);
            sidereon_exact_cache_entry_free(published);
        }

        result = SidereonExactCacheOpenResult::Owner;
        entry = ptr::null_mut();
        owner = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open_single_flight(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    &options,
                    &mut result,
                    &mut entry,
                    &mut owner,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(result, SidereonExactCacheOpenResult::Hit);
        assert!(!entry.is_null());
        assert!(owner.is_null());
        unsafe { sidereon_exact_cache_entry_free(entry) };
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn c_exact_cache_single_flight_maps_live_owner_wait_timeout() {
        let identity = exact_cache_test_identity();
        let (root, stable_c) = exact_cache_test_paths("single-flight-timeout");
        let mut owner_options = default_single_flight_options();
        owner_options.poll_interval_ms = 1;
        owner_options.heartbeat_interval_ms = 5;
        owner_options.liveness_timeout_ms = 200;
        owner_options.wait_timeout_ms = 1_000;

        let mut result = SidereonExactCacheOpenResult::Hit;
        let mut entry = ptr::null_mut();
        let mut owner = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open_single_flight(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    &owner_options,
                    &mut result,
                    &mut entry,
                    &mut owner,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(result, SidereonExactCacheOpenResult::Owner);

        let mut waiter_options = owner_options;
        waiter_options.wait_timeout_ms = 20;
        let mut waiter_result = SidereonExactCacheOpenResult::Owner;
        let mut waiter_entry = ptr::dangling_mut::<SidereonExactCacheEntry>();
        let mut waiter_owner = ptr::dangling_mut::<SidereonExactCacheOwner>();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open_single_flight(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    &waiter_options,
                    &mut waiter_result,
                    &mut waiter_entry,
                    &mut waiter_owner,
                )
            },
            SidereonStatus::Timeout
        );
        assert_eq!(waiter_result, SidereonExactCacheOpenResult::Hit);
        assert!(waiter_entry.is_null());
        assert!(waiter_owner.is_null());

        unsafe { sidereon_exact_cache_owner_free(owner) };
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn c_exact_cache_single_flight_rejects_invalid_options_without_fallback() {
        let identity = exact_cache_test_identity();
        let (root, stable_c) = exact_cache_test_paths("single-flight-options");
        let defaults = default_single_flight_options();

        for options in [
            SidereonExactCacheSingleFlightOptions {
                poll_interval_ms: 0,
                ..defaults
            },
            SidereonExactCacheSingleFlightOptions {
                heartbeat_interval_ms: 0,
                ..defaults
            },
            SidereonExactCacheSingleFlightOptions {
                liveness_timeout_ms: 0,
                ..defaults
            },
            SidereonExactCacheSingleFlightOptions {
                wait_timeout_ms: 0,
                ..defaults
            },
            SidereonExactCacheSingleFlightOptions {
                heartbeat_interval_ms: defaults.liveness_timeout_ms,
                ..defaults
            },
            SidereonExactCacheSingleFlightOptions {
                struct_size: 0,
                ..defaults
            },
            SidereonExactCacheSingleFlightOptions {
                abi_version: u32::MAX,
                ..defaults
            },
        ] {
            let mut result = SidereonExactCacheOpenResult::Owner;
            let mut entry = ptr::dangling_mut::<SidereonExactCacheEntry>();
            let mut owner = ptr::dangling_mut::<SidereonExactCacheOwner>();
            assert_eq!(
                unsafe {
                    sidereon_exact_cache_open_single_flight(
                        stable_c.as_ptr(),
                        &identity,
                        SidereonDistributionSource::InMemory as u32,
                        &options,
                        &mut result,
                        &mut entry,
                        &mut owner,
                    )
                },
                SidereonStatus::InvalidArgument
            );
            assert_eq!(result, SidereonExactCacheOpenResult::Hit);
            assert!(entry.is_null());
            assert!(owner.is_null());
        }
        assert!(!root.exists());
    }

    #[test]
    fn cddis_rejects_unsupported_family_without_substitution() {
        let center = CString::new("igs").unwrap();
        // sidereon-core has no CDDIS location for this product.
        let core_product = unsafe {
            product_spec(
                "test",
                ProductInputs {
                    center: center.as_ptr(),
                    family: SidereonProductFamily::RinexNavigation as u32,
                    year: 2020,
                    month: 6,
                    day: 25,
                    sample: ptr::null(),
                    issue: ptr::null(),
                },
            )
        }
        .expect("product");
        assert!(core_product
            .distribution_location(DistributionSource::NasaCddis)
            .is_err());
        let mut location = MaybeUninit::<SidereonDistributionLocation>::uninit();
        let status = unsafe {
            sidereon_data_distribution_location(
                center.as_ptr(),
                SidereonProductFamily::RinexNavigation as u32,
                2020,
                6,
                25,
                ptr::null(),
                ptr::null(),
                SidereonDistributionSource::NasaCddis as u32,
                location.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
    }

    #[test]
    fn predicted_ionex_direct_locations_use_the_aiub_prd_archive() {
        for (center, year, month, day) in [
            ("cod_prd1", 2026, 7, 15),
            ("cod_prd2", 2026, 7, 16),
            ("cod_prd2", 2027, 1, 1),
        ] {
            let center = CString::new(center).unwrap();
            // sidereon-core's own direct location for the same request.
            let core_location = unsafe {
                product_spec(
                    "test",
                    ProductInputs {
                        center: center.as_ptr(),
                        family: SidereonProductFamily::Ionex as u32,
                        year,
                        month,
                        day,
                        sample: ptr::null(),
                        issue: ptr::null(),
                    },
                )
            }
            .expect("product")
            .distribution_location(DistributionSource::Direct)
            .expect("core location");
            let mut location = MaybeUninit::<SidereonDistributionLocation>::uninit();
            let status = unsafe {
                sidereon_data_distribution_location(
                    center.as_ptr(),
                    SidereonProductFamily::Ionex as u32,
                    year,
                    month,
                    day,
                    ptr::null(),
                    ptr::null(),
                    SidereonDistributionSource::Direct as u32,
                    location.as_mut_ptr(),
                )
            };
            assert_eq!(status, SidereonStatus::Ok);
            let location = unsafe { location.assume_init() };
            assert_eq!(
                location.compression,
                compression_from_core(core_location.compression)
            );
            assert_eq!(
                unsafe { CStr::from_ptr(location.original_url.as_ptr()) }
                    .to_str()
                    .unwrap(),
                core_location.original_url.as_deref().expect("direct URL")
            );
        }
    }

    #[test]
    fn c_next_issue_due_maps_identity_due_time_and_split_coverage() {
        let center = CString::new("igs_ult").unwrap();
        // sidereon-core's own next issue for the same center and instant.
        let core_center =
            unsafe { center_from_c("test", "center", center.as_ptr()) }.expect("center");
        let core_issue = core_data::next_issue_due(
            core_center,
            ProductType::Sp3,
            ProductDateTime::new(ProductDate::new(2026, 8, 4).expect("date"), 2, 59, 59)
                .expect("instant"),
        )
        .expect("core next issue");
        let mut written = usize::MAX;
        let mut required = usize::MAX;
        assert_eq!(
            unsafe {
                sidereon_data_next_issue_due_json(
                    center.as_ptr(),
                    SidereonProductFamily::Sp3 as u32,
                    2026,
                    8,
                    4,
                    2,
                    59,
                    59,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 0);
        assert!(required > 0);

        let mut bytes = vec![0_u8; required];
        assert_eq!(
            unsafe {
                sidereon_data_next_issue_due_json(
                    center.as_ptr(),
                    SidereonProductFamily::Sp3 as u32,
                    2026,
                    8,
                    4,
                    2,
                    59,
                    59,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, required);
        let value: serde_json::Value =
            serde_json::from_slice(&bytes[..written]).expect("nominal issue JSON");
        assert_eq!(
            value["identity"],
            product_identity_json(&core_issue.identity)
        );
        assert_eq!(value["due_at"], core_issue.due_at.to_string());
        assert_eq!(
            value["covers"]["observed"],
            nominal_coverage_interval_json(core_issue.covers.observed)
        );
        assert_eq!(
            value["covers"]["predicted"],
            nominal_coverage_interval_json(core_issue.covers.predicted)
        );
    }

    #[test]
    fn c_next_issue_due_rejects_unsupported_schedule() {
        let center = CString::new("wum_nrt").unwrap();
        // sidereon-core has no issue schedule for this center.
        let core_center =
            unsafe { center_from_c("test", "center", center.as_ptr()) }.expect("center");
        assert!(core_data::next_issue_due(
            core_center,
            ProductType::Sp3,
            ProductDateTime::new(ProductDate::new(2026, 8, 4).expect("date"), 0, 0, 0)
                .expect("instant"),
        )
        .is_err());
        let mut written = usize::MAX;
        let mut required = usize::MAX;
        assert_eq!(
            unsafe {
                sidereon_data_next_issue_due_json(
                    center.as_ptr(),
                    SidereonProductFamily::Sp3 as u32,
                    2026,
                    8,
                    4,
                    0,
                    0,
                    0,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
    }

    #[test]
    fn test_data_catalog_error_all_variants_mapped() {
        let cases: Vec<(DataCatalogError, &'static str)> = vec![
            (
                DataCatalogError::UnknownCenter("unknown_c".to_string()),
                "unknown_center",
            ),
            (
                DataCatalogError::UnknownProductType("unknown_pt".to_string()),
                "unknown_product_type",
            ),
            (
                DataCatalogError::UnsupportedProduct {
                    center: AnalysisCenter::Cod,
                    product_type: ProductType::Sp3,
                },
                "unsupported_product",
            ),
            (
                DataCatalogError::UnsupportedDistribution {
                    source: DistributionSource::Direct,
                    product_type: ProductType::Sp3,
                },
                "unsupported_distribution",
            ),
            (
                DataCatalogError::UnsupportedProductEra {
                    center: AnalysisCenter::Cod,
                    product_type: ProductType::Sp3,
                    date: ProductDate {
                        year: 2020,
                        month: 1,
                        day: 2,
                    },
                },
                "unsupported_product_era",
            ),
            (
                DataCatalogError::UnsupportedDistributionEra {
                    source: DistributionSource::Direct,
                    center: AnalysisCenter::Cod,
                    product_type: ProductType::Sp3,
                    date: ProductDate {
                        year: 2020,
                        month: 1,
                        day: 2,
                    },
                },
                "unsupported_distribution_era",
            ),
            (
                DataCatalogError::NoDistributionSources,
                "no_distribution_sources",
            ),
            (
                DataCatalogError::InvalidOfficialFilename("bad..name".to_string()),
                "invalid_official_filename",
            ),
            (
                DataCatalogError::InconsistentProductIdentity {
                    field: "official_filename",
                },
                "inconsistent_product_identity",
            ),
            (
                DataCatalogError::NoOpenMirror {
                    center: "cod".to_string(),
                    product_type: "sp3".to_string(),
                },
                "no_open_mirror",
            ),
            (
                DataCatalogError::InvalidDate {
                    year: 2026,
                    month: 13,
                    day: 40,
                },
                "invalid_date",
            ),
            (DataCatalogError::DateOutOfRange, "date_out_of_range"),
            (
                DataCatalogError::DateBeforeGpsEpoch(ProductDate {
                    year: 1970,
                    month: 1,
                    day: 1,
                }),
                "date_before_gps_epoch",
            ),
            (
                DataCatalogError::InvalidGpsDayOfWeek(7),
                "invalid_gps_day_of_week",
            ),
            (
                DataCatalogError::InvalidSample("99X".to_string()),
                "invalid_sample",
            ),
            (
                DataCatalogError::UnsupportedSample {
                    center: AnalysisCenter::Cod,
                    product_type: ProductType::Sp3,
                    sample: "99X".to_string(),
                },
                "unsupported_sample",
            ),
            (
                DataCatalogError::InvalidSpan("99D".to_string()),
                "invalid_span",
            ),
            (
                DataCatalogError::InvalidIssue("9999".to_string()),
                "invalid_issue",
            ),
            (
                DataCatalogError::MissingIssue {
                    center: AnalysisCenter::IgsUlt,
                },
                "missing_issue",
            ),
            (
                DataCatalogError::UnexpectedIssue {
                    center: AnalysisCenter::Cod,
                },
                "unexpected_issue",
            ),
            (
                DataCatalogError::UnsupportedIssue {
                    center: AnalysisCenter::IgsUlt,
                    issue: "0130".to_string(),
                },
                "unsupported_issue",
            ),
            (
                DataCatalogError::InvalidDateTime {
                    hour: 25,
                    minute: 61,
                    second: 62,
                },
                "invalid_date_time",
            ),
            (DataCatalogError::NoUltraIssue, "no_ultra_issue"),
            (
                DataCatalogError::NoAvailableUltraIssue,
                "no_available_ultra_issue",
            ),
            (
                DataCatalogError::UnsupportedNominalSchedule {
                    center: AnalysisCenter::WumNrt,
                    product_type: ProductType::Sp3,
                },
                "unsupported_nominal_schedule",
            ),
            (
                DataCatalogError::UnrecognizedArchiveListing {
                    reason: "bad grammar".to_string(),
                },
                "unrecognized_archive_listing",
            ),
            (
                DataCatalogError::InvalidStation("BADSTATION".to_string()),
                "invalid_station",
            ),
            (
                DataCatalogError::InvalidCoordinate {
                    lat_deg_bits: 4636737291354636288,
                    lon_deg_bits: 4636737291354636288,
                },
                "invalid_coordinate",
            ),
            (
                DataCatalogError::InvalidTileIndex {
                    lat_index: -95,
                    lon_index: 185,
                },
                "invalid_tile_index",
            ),
            (
                DataCatalogError::InvalidTileId("invalid_tile".to_string()),
                "invalid_tile_id",
            ),
        ];

        assert_eq!(cases.len(), 30);
        for (err, expected_kind) in cases {
            let node = data_catalog_error_value(&err);
            assert_eq!(node["kind"], expected_kind);
        }

        let bad_date = DataCatalogError::InvalidDate {
            year: 2026,
            month: 13,
            day: 40,
        };
        let bad_date_node = data_catalog_error_value(&bad_date);
        assert_eq!(bad_date_node["kind"], "invalid_date");
        assert_eq!(bad_date_node["fields"]["year"], 2026);
        assert_eq!(bad_date_node["fields"]["month"], 13);
        assert_eq!(bad_date_node["fields"]["day"], 40);

        let lat_bits = (-0.0f64).to_bits();
        let lon_bits = 0x7ff8_0000_0000_1234u64;
        let bad_coord = DataCatalogError::InvalidCoordinate {
            lat_deg_bits: lat_bits,
            lon_deg_bits: lon_bits,
        };
        let coord_node = data_catalog_error_value(&bad_coord);
        assert_eq!(coord_node["kind"], "invalid_coordinate");
        assert_eq!(coord_node["fields"]["lat_deg_bits"], lat_bits);
        assert_eq!(coord_node["fields"]["lon_deg_bits"], lon_bits);
        assert_eq!(coord_node["fields"]["lat_deg"]["decimal"], "-0");
        assert_eq!(
            coord_node["fields"]["lat_deg"]["bits_hex"],
            format!("{:016x}", lat_bits)
        );
        assert_eq!(coord_node["fields"]["lon_deg"]["decimal"], "NaN");
        assert_eq!(
            coord_node["fields"]["lon_deg"]["bits_hex"],
            format!("{:016x}", lon_bits)
        );
        assert_eq!(
            coord_node["fields"]["latitude_deg"]["bits_hex"],
            format!("{:016x}", lat_bits)
        );
        assert_eq!(
            coord_node["fields"]["longitude_deg"]["bits_hex"],
            format!("{:016x}", lon_bits)
        );
        assert_ne!(
            coord_node["fields"]["lat_deg"]["bits_hex"],
            coord_node["fields"]["lon_deg"]["bits_hex"]
        );

        let payload_cases: Vec<(DataCatalogError, Value)> = vec![
            (
                DataCatalogError::UnknownCenter("unknown_c".into()),
                json!({"center":"unknown_c"}),
            ),
            (
                DataCatalogError::UnknownProductType("unknown_pt".into()),
                json!({"product_type":"unknown_pt"}),
            ),
            (
                DataCatalogError::UnsupportedProduct {
                    center: AnalysisCenter::Cod,
                    product_type: ProductType::Sp3,
                },
                json!({"center":"cod","product_type":"sp3"}),
            ),
            (
                DataCatalogError::UnsupportedDistribution {
                    source: DistributionSource::Direct,
                    product_type: ProductType::Sp3,
                },
                json!({"source":"direct","product_type":"sp3"}),
            ),
            (
                DataCatalogError::UnsupportedProductEra {
                    center: AnalysisCenter::Cod,
                    product_type: ProductType::Sp3,
                    date: ProductDate {
                        year: 2020,
                        month: 1,
                        day: 2,
                    },
                },
                json!({"center":"cod","product_type":"sp3","year":2020,"month":1,"day":2,"date":"2020-01-02"}),
            ),
            (
                DataCatalogError::UnsupportedDistributionEra {
                    source: DistributionSource::Direct,
                    center: AnalysisCenter::Cod,
                    product_type: ProductType::Sp3,
                    date: ProductDate {
                        year: 2020,
                        month: 1,
                        day: 2,
                    },
                },
                json!({"source":"direct","center":"cod","product_type":"sp3","year":2020,"month":1,"day":2,"date":"2020-01-02"}),
            ),
            (
                DataCatalogError::InvalidOfficialFilename("bad..name".into()),
                json!({"filename":"bad..name"}),
            ),
            (
                DataCatalogError::InconsistentProductIdentity {
                    field: "official_filename",
                },
                json!({"field":"official_filename"}),
            ),
            (
                DataCatalogError::NoOpenMirror {
                    center: "cod".into(),
                    product_type: "sp3".into(),
                },
                json!({"center":"cod","product_type":"sp3"}),
            ),
            (
                DataCatalogError::DateBeforeGpsEpoch(ProductDate {
                    year: 1970,
                    month: 1,
                    day: 1,
                }),
                json!({"year":1970,"month":1,"day":1,"date":"1970-01-01"}),
            ),
            (
                DataCatalogError::InvalidGpsDayOfWeek(7),
                json!({"day_of_week":7}),
            ),
            (
                DataCatalogError::InvalidSample("99X".into()),
                json!({"sample":"99X"}),
            ),
            (
                DataCatalogError::UnsupportedSample {
                    center: AnalysisCenter::Cod,
                    product_type: ProductType::Sp3,
                    sample: "99X".into(),
                },
                json!({"center":"cod","product_type":"sp3","sample":"99X"}),
            ),
            (
                DataCatalogError::InvalidSpan("99D".into()),
                json!({"span":"99D"}),
            ),
            (
                DataCatalogError::InvalidIssue("9999".into()),
                json!({"issue":"9999"}),
            ),
            (
                DataCatalogError::MissingIssue {
                    center: AnalysisCenter::IgsUlt,
                },
                json!({"center":"igs_ult"}),
            ),
            (
                DataCatalogError::UnexpectedIssue {
                    center: AnalysisCenter::Cod,
                },
                json!({"center":"cod"}),
            ),
            (
                DataCatalogError::UnsupportedIssue {
                    center: AnalysisCenter::IgsUlt,
                    issue: "0130".into(),
                },
                json!({"center":"igs_ult","issue":"0130"}),
            ),
            (
                DataCatalogError::InvalidDateTime {
                    hour: 25,
                    minute: 61,
                    second: 62,
                },
                json!({"hour":25,"minute":61,"second":62}),
            ),
            (
                DataCatalogError::UnsupportedNominalSchedule {
                    center: AnalysisCenter::WumNrt,
                    product_type: ProductType::Sp3,
                },
                json!({"center":"wum_nrt","product_type":"sp3"}),
            ),
            (
                DataCatalogError::UnrecognizedArchiveListing {
                    reason: "bad grammar".into(),
                },
                json!({"reason":"bad grammar"}),
            ),
            (
                DataCatalogError::InvalidStation("BADSTATION".into()),
                json!({"station":"BADSTATION"}),
            ),
            (
                DataCatalogError::InvalidTileIndex {
                    lat_index: -95,
                    lon_index: 185,
                },
                json!({"lat_index":-95,"lon_index":185}),
            ),
            (
                DataCatalogError::InvalidTileId("invalid_tile".into()),
                json!({"tile_id":"invalid_tile"}),
            ),
        ];
        for (error, expected_fields) in payload_cases {
            assert_eq!(data_catalog_error_value(&error)["fields"], expected_fields);
        }

        assert_eq!(
            DataCatalogError::UnknownCenter("unknown_c".into()).to_string(),
            "unknown analysis center \"unknown_c\""
        );
    }

    #[test]
    fn test_exact_product_set_error_all_variants_mapped() {
        let center_a = CString::new("cod").unwrap();
        let core_product_a = unsafe {
            product_spec(
                "test",
                ProductInputs {
                    center: center_a.as_ptr(),
                    family: SidereonProductFamily::Sp3 as u32,
                    year: 2026,
                    month: 7,
                    day: 12,
                    sample: ptr::null(),
                    issue: ptr::null(),
                },
            )
        }
        .expect("product a");
        let mut core_id_a = core_product_a.identity().expect("core identity a");
        core_id_a.format_version = Some("d".to_string());

        let center_b = CString::new("esa").unwrap();
        let core_product_b = unsafe {
            product_spec(
                "test",
                ProductInputs {
                    center: center_b.as_ptr(),
                    family: SidereonProductFamily::RinexClock as u32,
                    year: 2026,
                    month: 7,
                    day: 12,
                    sample: ptr::null(),
                    issue: ptr::null(),
                },
            )
        }
        .expect("product b");
        let core_id_b = core_product_b.identity().expect("core identity b");

        let cases: Vec<(ExactProductSetError, &'static str)> = vec![
            (ExactProductSetError::EmptyExpected, "empty_expected"),
            (
                ExactProductSetError::InvalidExpected {
                    index: 1,
                    source: DataCatalogError::DateOutOfRange,
                },
                "invalid_expected",
            ),
            (
                ExactProductSetError::InvalidAvailable {
                    index: 2,
                    source: DataCatalogError::NoDistributionSources,
                },
                "invalid_available",
            ),
            (
                ExactProductSetError::Mismatch {
                    missing: vec![core_id_a.clone(), core_id_b.clone()],
                    unexpected: vec![core_id_b.clone(), core_id_a.clone()],
                    duplicate_expected: vec![core_id_a.clone()],
                    duplicate_available: vec![core_id_b.clone()],
                },
                "mismatch",
            ),
        ];

        assert_eq!(cases.len(), 4);
        for (err, expected_kind) in &cases {
            let node = exact_product_set_error_value(err);
            assert_eq!(node["kind"], *expected_kind);
        }

        // EmptyExpected fields
        let empty_node = exact_product_set_error_value(&ExactProductSetError::EmptyExpected);
        assert_eq!(empty_node["kind"], "empty_expected");
        assert_eq!(empty_node["fields"], serde_json::json!({}));

        // Nested InvalidExpected assertions
        let inv_exp_err = ExactProductSetError::InvalidExpected {
            index: 1,
            source: DataCatalogError::DateOutOfRange,
        };
        let inv_exp_node = exact_product_set_error_value(&inv_exp_err);
        assert_eq!(inv_exp_node["kind"], "invalid_expected");
        assert_eq!(inv_exp_node["fields"]["index"], 1);
        assert_eq!(
            inv_exp_node["fields"]["source"]["kind"],
            "date_out_of_range"
        );

        // Nested InvalidAvailable assertions
        let inv_avail_err = ExactProductSetError::InvalidAvailable {
            index: 2,
            source: DataCatalogError::NoDistributionSources,
        };
        let inv_avail_node = exact_product_set_error_value(&inv_avail_err);
        assert_eq!(inv_avail_node["kind"], "invalid_available");
        assert_eq!(inv_avail_node["fields"]["index"], 2);
        assert_eq!(
            inv_avail_node["fields"]["source"]["kind"],
            "no_distribution_sources"
        );

        // Mismatch assertions covering all 4 vectors, order, and all ProductIdentity fields
        let mismatch_err = ExactProductSetError::Mismatch {
            missing: vec![core_id_a.clone(), core_id_b.clone()],
            unexpected: vec![core_id_b.clone(), core_id_a.clone()],
            duplicate_expected: vec![core_id_a.clone()],
            duplicate_available: vec![core_id_b.clone()],
        };
        let node = exact_product_set_error_value(&mismatch_err);
        assert_eq!(node["kind"], "mismatch");
        let fields = &node["fields"];

        let assert_id_a = |item: &Value| {
            assert_eq!(item["family"], "sp3");
            assert_eq!(item["analysis_center"], "cod");
            assert_eq!(item["publisher"], "COD");
            assert_eq!(item["solution"], "final");
            assert_eq!(item["solution_class"], "final");
            assert_eq!(item["campaign"], "MGX");
            assert_eq!(item["version"], 0);
            assert_eq!(item["filename_version"], 0);
            assert_eq!(item["date"], "2026-07-12");
            assert_eq!(item["year"], 2026);
            assert_eq!(item["month"], 7);
            assert_eq!(item["day"], 12);
            assert_eq!(item["issue"], "0000");
            assert_eq!(item["span"], "01D");
            assert_eq!(item["sample"], "05M");
            assert_eq!(
                item["official_filename"],
                "COD0MGXFIN_20261930000_01D_05M_ORB.SP3"
            );
            assert_eq!(item["format"], "SP3");
            assert_eq!(item["format_version"], "d");
            assert_eq!(item["prediction_horizon_days"], Value::Null);
        };

        let assert_id_b = |item: &Value| {
            assert_eq!(item["family"], "clk");
            assert_eq!(item["analysis_center"], "esa");
            assert_eq!(item["publisher"], "ESA");
            assert_eq!(item["solution"], "final");
            assert_eq!(item["solution_class"], "final");
            assert_eq!(item["campaign"], "MGN");
            assert_eq!(item["version"], 0);
            assert_eq!(item["filename_version"], 0);
            assert_eq!(item["date"], "2026-07-12");
            assert_eq!(item["year"], 2026);
            assert_eq!(item["month"], 7);
            assert_eq!(item["day"], 12);
            assert_eq!(item["issue"], "0000");
            assert_eq!(item["span"], "01D");
            assert_eq!(item["sample"], "30S");
            assert_eq!(
                item["official_filename"],
                "ESA0MGNFIN_20261930000_01D_30S_CLK.CLK"
            );
            assert_eq!(item["format"], "RINEX_CLK");
            assert_eq!(item["format_version"], Value::Null);
            assert_eq!(item["prediction_horizon_days"], Value::Null);
        };

        // Assert 4 vectors with distinct lengths and opposite orders
        assert_eq!(fields["missing"].as_array().unwrap().len(), 2);
        assert_id_a(&fields["missing"][0]);
        assert_id_b(&fields["missing"][1]);

        assert_eq!(fields["unexpected"].as_array().unwrap().len(), 2);
        assert_id_b(&fields["unexpected"][0]);
        assert_id_a(&fields["unexpected"][1]);

        assert_eq!(fields["duplicate_expected"].as_array().unwrap().len(), 1);
        assert_id_a(&fields["duplicate_expected"][0]);

        assert_eq!(fields["duplicate_available"].as_array().unwrap().len(), 1);
        assert_id_b(&fields["duplicate_available"][0]);
    }

    #[test]
    fn test_exact_cache_error_all_variants_mapped() {
        let cases: Vec<(ExactCacheError, &'static str)> = vec![
            (
                ExactCacheError::Identity(DataCatalogError::InvalidDate {
                    year: 2026,
                    month: 13,
                    day: 1,
                }),
                "identity",
            ),
            (ExactCacheError::InvalidEntryId, "invalid_entry_id"),
            (
                ExactCacheError::InvalidCommit("mismatched digest"),
                "invalid_commit",
            ),
            (
                ExactCacheError::Io {
                    operation: "open_read",
                    source: std::io::Error::from_raw_os_error(2),
                },
                "io",
            ),
            (ExactCacheError::LockTimeout, "lock_timeout"),
            (
                ExactCacheError::SingleFlightTimeout,
                "single_flight_timeout",
            ),
            (
                ExactCacheError::SingleFlightOwnershipLost,
                "single_flight_ownership_lost",
            ),
            (
                ExactCacheError::InvalidSingleFlightOptions,
                "invalid_single_flight_options",
            ),
            (ExactCacheError::UnsupportedPlatform, "unsupported_platform"),
        ];

        assert_eq!(cases.len(), 9);
        for (err, expected_kind) in cases {
            let node = exact_cache_error_value(&err);
            assert_eq!(node["kind"], expected_kind);
        }

        let io_err = ExactCacheError::Io {
            operation: "test_op",
            source: std::io::Error::from_raw_os_error(2),
        };
        let io_node = exact_cache_error_value(&io_err);
        assert_eq!(io_node["kind"], "io");
        assert_eq!(io_node["fields"]["operation"], "test_op");
        assert_eq!(io_node["fields"]["raw_os_error"], 2);
        assert!(io_node["fields"]["kind"].is_string());
        assert!(io_node["fields"]["message"].is_string());
    }

    #[test]
    fn test_public_refusal_and_success_catalog_group() {
        clear_engine_error();
        let center = CString::new("cod").unwrap();
        let mut out = MaybeUninit::<SidereonProductIdentity>::uninit();

        let status = unsafe {
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                13,
                12,
                ptr::null(),
                ptr::null(),
                out.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::Catalog);
        assert!(info.payload_len > 0);
        let payload: Value = serde_json::from_str(&payload_str).expect("valid JSON payload");
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "catalog");
        assert_eq!(payload["operation"], "sidereon_data_product_identity");
        assert_eq!(payload["error"]["kind"], "invalid_date");
        assert_eq!(payload["error"]["fields"]["year"], 2026);
        assert_eq!(payload["error"]["fields"]["month"], 13);
        assert_eq!(payload["error"]["fields"]["day"], 12);

        let status = unsafe {
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                7,
                12,
                ptr::null(),
                ptr::null(),
                out.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());
    }

    #[test]
    fn test_public_refusal_and_success_set_group() {
        clear_engine_error();
        let identity = exact_cache_test_identity();

        let status =
            unsafe { sidereon_data_validate_exact_product_set(ptr::null(), 0, &identity, 1) };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::Catalog);
        assert!(info.payload_len > 0);
        let payload: Value = serde_json::from_str(&payload_str).expect("valid JSON payload");
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "catalog");
        assert_eq!(
            payload["operation"],
            "sidereon_data_validate_exact_product_set"
        );
        assert_eq!(payload["error"]["kind"], "empty_expected");

        let status =
            unsafe { sidereon_data_validate_exact_product_set(&identity, 1, &identity, 1) };
        assert_eq!(status, SidereonStatus::Ok);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());
    }

    fn open_identity(
        center: &str,
        family: SidereonProductFamily,
        (year, month, day): (i32, u8, u8),
        issue: Option<&str>,
    ) -> SidereonProductIdentity {
        let center = CString::new(center).unwrap();
        let issue = issue.map(|issue| CString::new(issue).unwrap());
        let mut identity = MaybeUninit::<SidereonProductIdentity>::uninit();
        assert_eq!(
            unsafe {
                sidereon_data_product_identity(
                    center.as_ptr(),
                    family as u32,
                    year,
                    month,
                    day,
                    ptr::null(),
                    issue.as_ref().map_or(ptr::null(), |issue| issue.as_ptr()),
                    identity.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        unsafe { identity.assume_init() }
    }

    /// Expected and available letters, then the missing, unexpected, duplicate
    /// expected and duplicate available ones. `o` has no format version; `c`,
    /// `d` and `e` state one, in sorting order.
    type SetCase = (&'static str, &'static str, Option<[&'static str; 4]>);

    #[test]
    fn product_set_accepts_an_open_format_version() {
        let ionex = open_identity(
            "cod_prd1",
            SidereonProductFamily::Ionex,
            (2026, 12, 22),
            None,
        );
        let sp3 = open_identity(
            "esa_ult",
            SidereonProductFamily::Sp3,
            (2026, 10, 30),
            Some("1800"),
        );
        let cases: [SetCase; 23] = [
            ("o", "c", None),
            ("o", "o", None),
            ("c", "c", None),
            ("c", "d", Some(["c", "d", "", ""])),
            ("c", "o", Some(["c", "o", "", ""])),
            ("o", "", Some(["o", "", "", ""])),
            ("o", "cd", Some(["o", "cd", "", ""])),
            ("o", "cde", Some(["o", "cde", "", ""])),
            ("o", "oc", Some(["o", "oc", "", ""])),
            ("o", "cc", Some(["", "", "", "c"])),
            ("oc", "c", Some(["o", "", "", ""])),
            ("oc", "d", Some(["c", "", "", ""])),
            ("oc", "cd", None),
            ("oc", "de", Some(["oc", "de", "", ""])),
            ("oc", "cde", Some(["o", "de", "", ""])),
            ("oc", "oc", None),
            ("oc", "o", Some(["c", "", "", ""])),
            ("oo", "c", Some(["", "", "o", ""])),
            ("oo", "cd", Some(["o", "cd", "o", ""])),
            ("cd", "cd", None),
            ("cd", "c", Some(["d", "", "", ""])),
            ("c", "cd", Some(["", "d", "", ""])),
            ("cc", "c", Some(["", "", "c", ""])),
        ];
        for (open, versions) in [
            (ionex, ["IONEX-1.0", "IONEX-1.1", "IONEX-1.2"]),
            (sp3, ["SP3-b", "SP3-c", "SP3-d"]),
        ] {
            assert_eq!(open.has_format_version, 0);
            let version = |letter: char| match letter {
                'o' => None,
                'c' => Some(versions[0]),
                'd' => Some(versions[1]),
                _ => Some(versions[2]),
            };
            let list = |letters: &str| {
                letters
                    .chars()
                    .map(|letter| {
                        let mut identity = open;
                        if let Some(version) = version(letter) {
                            identity.has_format_version = 1;
                            identity.format_version =
                                fixed_text("test", "format_version", version).unwrap();
                        }
                        identity
                    })
                    .collect::<Vec<_>>()
            };
            for (expected, available, mismatch) in cases {
                for reverse in [false, true] {
                    let (mut want, mut have) = (list(expected), list(available));
                    if reverse {
                        want.reverse();
                        have.reverse();
                    }
                    let status = unsafe {
                        sidereon_data_validate_exact_product_set(
                            want.as_ptr(),
                            want.len(),
                            have.as_ptr(),
                            have.len(),
                        )
                    };
                    let Some(lists) = mismatch else {
                        assert_eq!(status, SidereonStatus::Ok, "{expected} {available}");
                        continue;
                    };
                    assert_eq!(
                        status,
                        SidereonStatus::InvalidArgument,
                        "{expected} {available}"
                    );
                    let (_, payload) = get_last_engine_error_two_pass();
                    let payload: Value = serde_json::from_str(&payload).unwrap();
                    assert_eq!(payload["error"]["kind"], "mismatch");
                    let names = [
                        "missing",
                        "unexpected",
                        "duplicate_expected",
                        "duplicate_available",
                    ];
                    for (name, letters) in names.into_iter().zip(lists) {
                        let found: Vec<_> = payload["error"]["fields"][name]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|identity| identity["format_version"].as_str())
                            .collect();
                        let wanted: Vec<_> = letters.chars().map(version).collect();
                        assert_eq!(found, wanted, "{expected} {available} {name}");
                    }
                }
            }
        }
    }

    #[test]
    fn test_public_refusal_and_success_cache_group() {
        clear_engine_error();
        let identity = exact_cache_test_identity();
        let (root, stable_c) = exact_cache_test_paths("refusal-success-cache");

        let mut cache = ptr::null_mut();
        let status = unsafe {
            sidereon_exact_cache_open(
                stable_c.as_ptr(),
                &identity,
                SidereonDistributionSource::InMemory as u32,
                1_000,
                &mut cache,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!cache.is_null());

        let mut blocked = ptr::null_mut();
        let status = unsafe {
            sidereon_exact_cache_open(
                stable_c.as_ptr(),
                &identity,
                SidereonDistributionSource::InMemory as u32,
                0,
                &mut blocked,
            )
        };
        assert_eq!(status, SidereonStatus::Timeout);
        assert!(blocked.is_null());

        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::ExactCache);
        assert!(info.payload_len > 0);
        let payload: Value = serde_json::from_str(&payload_str).expect("valid JSON payload");
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "exact_cache");
        assert_eq!(payload["operation"], "sidereon_exact_cache_open");
        assert_eq!(payload["error"]["kind"], "lock_timeout");

        let mut hit = false;
        let mut read_entry = ptr::null_mut();
        let status = unsafe { sidereon_exact_cache_read(cache, &mut hit, &mut read_entry) };
        assert_eq!(status, SidereonStatus::Ok);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());

        unsafe {
            if !read_entry.is_null() {
                sidereon_exact_cache_entry_free(read_entry);
            }
            sidereon_exact_cache_free(cache);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn test_seeded_success_clearing() {
        clear_engine_error();
        let center = CString::new("cod").unwrap();
        let mut out = MaybeUninit::<SidereonProductIdentity>::uninit();

        let status = unsafe {
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                13,
                12,
                ptr::null(),
                ptr::null(),
                out.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let (info, _) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::Catalog);

        let status = unsafe {
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                7,
                12,
                ptr::null(),
                ptr::null(),
                out.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());

        let mut refused = MaybeUninit::<SidereonProductIdentity>::uninit();
        let status = unsafe {
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                13,
                12,
                ptr::null(),
                ptr::null(),
                refused.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let (info, _) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::Catalog);

        let identity = unsafe { out.assume_init() };
        let status =
            unsafe { sidereon_data_validate_exact_product_set(&identity, 1, &identity, 1) };
        assert_eq!(status, SidereonStatus::Ok);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());
    }

    #[test]
    fn test_seeded_early_argument_clearing() {
        clear_engine_error();
        let center = CString::new("cod").unwrap();
        let identity = exact_cache_test_identity();

        let trigger_refusal = || {
            let mut refusal_out = MaybeUninit::<SidereonProductIdentity>::uninit();
            let status = unsafe {
                sidereon_data_product_identity(
                    center.as_ptr(),
                    SidereonProductFamily::Sp3 as u32,
                    2026,
                    13,
                    12,
                    ptr::null(),
                    ptr::null(),
                    refusal_out.as_mut_ptr(),
                )
            };
            assert_eq!(status, SidereonStatus::InvalidArgument);
            let (info, _) = get_last_engine_error_two_pass();
            assert_eq!(info.family, SidereonEngineErrorFamily::Catalog);
            assert!(info.payload_len > 0);
        };

        // 1. Catalog producer early arg failure: null center
        trigger_refusal();
        let mut out = MaybeUninit::<SidereonProductIdentity>::uninit();
        let status = unsafe {
            sidereon_data_product_identity(
                ptr::null(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                7,
                12,
                ptr::null(),
                ptr::null(),
                out.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());

        // 2. Catalog producer early arg failure: null out_identity
        trigger_refusal();
        let status = unsafe {
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                7,
                12,
                ptr::null(),
                ptr::null(),
                ptr::null_mut(),
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());

        // 3. Set producer early arg failure: null expected with count > 0
        trigger_refusal();
        let (seeded_info, _) = get_last_engine_error_two_pass();
        assert_eq!(seeded_info.family, SidereonEngineErrorFamily::Catalog);
        assert!(seeded_info.payload_len > 0);
        let status =
            unsafe { sidereon_data_validate_exact_product_set(ptr::null(), 1, &identity, 1) };
        assert_eq!(status, SidereonStatus::NullPointer);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());

        // 4. Cache producer early arg failure: null root_path
        trigger_refusal();
        let (seeded_info, _) = get_last_engine_error_two_pass();
        assert_eq!(seeded_info.family, SidereonEngineErrorFamily::Catalog);
        assert!(seeded_info.payload_len > 0);
        let mut cache = ptr::null_mut();
        let status = unsafe {
            sidereon_exact_cache_open(
                ptr::null(),
                &identity,
                SidereonDistributionSource::InMemory as u32,
                1_000,
                &mut cache,
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());

        // 5. Two-pass JSON producer early arg failure: null center
        trigger_refusal();
        let (seeded_info, _) = get_last_engine_error_two_pass();
        assert_eq!(seeded_info.family, SidereonEngineErrorFamily::Catalog);
        assert!(seeded_info.payload_len > 0);
        let mut written = 0;
        let mut required = 0;
        let status = unsafe {
            sidereon_data_next_issue_due_json(
                ptr::null(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                8,
                4,
                0,
                0,
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        let (info, payload_str) = get_last_engine_error_two_pass();
        assert_eq!(info.family, SidereonEngineErrorFamily::None);
        assert_eq!(info.payload_len, 0);
        assert!(payload_str.is_empty());
    }

    #[test]
    fn test_live_cache_entry_reader_and_free_retains_full_payload() {
        clear_engine_error();
        let identity = exact_cache_test_identity();
        let (root, stable_c) = exact_cache_test_paths("retain-full-payload");
        let product = b"payload retention product bytes";
        let archive = b"payload retention archive bytes";
        let provenance = b"{\"provenance\":\"retention\"}";

        let mut cache = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_open(
                    stable_c.as_ptr(),
                    &identity,
                    SidereonDistributionSource::InMemory as u32,
                    1_000,
                    &mut cache,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!cache.is_null());

        let mut published = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_exact_cache_publish(
                    cache,
                    product.as_ptr(),
                    product.len(),
                    archive.as_ptr(),
                    archive.len(),
                    provenance.as_ptr(),
                    provenance.len(),
                    &mut published,
                )
            },
            SidereonStatus::Ok
        );
        assert!(!published.is_null());

        let center = CString::new("cod").unwrap();
        let mut out_id = MaybeUninit::<SidereonProductIdentity>::uninit();
        let status = unsafe {
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                13,
                12,
                ptr::null(),
                ptr::null(),
                out_id.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        let (expected_info, expected_payload) = get_last_engine_error_two_pass();
        assert_eq!(expected_info.family, SidereonEngineErrorFamily::Catalog);
        assert!(expected_info.payload_len > 0);
        assert!(!expected_payload.is_empty());

        // 1. sidereon_exact_cache_entry_copy_bytes retains error
        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_exact_cache_entry_copy_bytes(
                    published,
                    SidereonExactCacheComponent::Product as u32,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let (info1, payload1) = get_last_engine_error_two_pass();
        assert_eq!(info1.family, expected_info.family);
        assert_eq!(info1.payload_len, expected_info.payload_len);
        assert_eq!(payload1, expected_payload);

        let mut buf = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_exact_cache_entry_copy_bytes(
                    published,
                    SidereonExactCacheComponent::Product as u32,
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(&buf[..written], product);
        let (info2, payload2) = get_last_engine_error_two_pass();
        assert_eq!(info2.family, expected_info.family);
        assert_eq!(info2.payload_len, expected_info.payload_len);
        assert_eq!(payload2, expected_payload);

        // 2. sidereon_exact_cache_entry_copy_path retains error
        written = 0;
        required = 0;
        assert_eq!(
            unsafe {
                sidereon_exact_cache_entry_copy_path(
                    published,
                    SidereonExactCacheComponent::Product as u32,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let (info3, payload3) = get_last_engine_error_two_pass();
        assert_eq!(info3.family, expected_info.family);
        assert_eq!(info3.payload_len, expected_info.payload_len);
        assert_eq!(payload3, expected_payload);

        // 3. sidereon_exact_cache_entry_copy_id retains error
        let mut id_buf = [0u8; 32];
        written = 0;
        required = 0;
        assert_eq!(
            unsafe {
                sidereon_exact_cache_entry_copy_id(
                    published,
                    id_buf.as_mut_ptr(),
                    id_buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let (info4, payload4) = get_last_engine_error_two_pass();
        assert_eq!(info4.family, expected_info.family);
        assert_eq!(info4.payload_len, expected_info.payload_len);
        assert_eq!(payload4, expected_payload);

        // 4. sidereon_exact_cache_single_flight_options_init retains error
        let mut options = MaybeUninit::<SidereonExactCacheSingleFlightOptions>::uninit();
        assert_eq!(
            unsafe { sidereon_exact_cache_single_flight_options_init(options.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let (info5, payload5) = get_last_engine_error_two_pass();
        assert_eq!(info5.family, expected_info.family);
        assert_eq!(info5.payload_len, expected_info.payload_len);
        assert_eq!(payload5, expected_payload);

        // 5. sidereon_exact_cache_entry_free retains error
        unsafe { sidereon_exact_cache_entry_free(published) };
        let (info6, payload6) = get_last_engine_error_two_pass();
        assert_eq!(info6.family, expected_info.family);
        assert_eq!(info6.payload_len, expected_info.payload_len);
        assert_eq!(payload6, expected_payload);

        // 6. sidereon_exact_cache_free retains error
        unsafe { sidereon_exact_cache_free(cache) };
        let (info7, payload7) = get_last_engine_error_two_pass();
        assert_eq!(info7.family, expected_info.family);
        assert_eq!(info7.payload_len, expected_info.payload_len);
        assert_eq!(payload7, expected_payload);

        let _ = fs::remove_dir_all(root);
        clear_engine_error();
    }
}

#[cfg(test)]
mod celestrak_error_tests {
    use super::*;

    #[test]
    fn catalog_errors_retain_gp_details() {
        let value = data_catalog_error_value(&DataCatalogError::InvalidCelestrakGpSelector {
            selector: "GROUP",
            value: "bad group".into(),
        });
        assert_eq!(value["kind"], "invalid_celestrak_gp_selector");
        assert_eq!(value["fields"]["selector"], "GROUP");
        assert_eq!(value["fields"]["value"], "bad group");
    }
}

#[cfg(test)]
mod gp_api_tests {
    use super::*;

    #[test]
    fn source_and_url_literals() {
        let mut bytes = [0u8; 256];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_navcen_constellation_url(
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
            b"https://www.navcen.uscg.gov/gps-constellation"
        );
        let group = b"active";
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_url(
                    0,
                    group.as_ptr(),
                    group.len(),
                    5,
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
            b"https://celestrak.org/NORAD/elements/gp.php?GROUP=active&FORMAT=JSON"
        );
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_catalog_number_url(
                    u64::MAX,
                    5,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        let payload: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["error"]["kind"], "invalid_celestrak_gp_selector");
        assert_eq!(payload["error"]["fields"]["selector"], "CATNR");
        assert_eq!(payload["error"]["fields"]["value"], "18446744073709551615");
    }

    #[test]
    fn response_preserves_raw_record() {
        let source = b"ISS (ZARYA)\r\n1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998\r\n2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560492\r\n";
        let mut response = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(
                    source.as_ptr(),
                    source.len(),
                    0,
                    &mut response,
                )
            },
            SidereonStatus::Ok
        );
        let (mut records, mut rejected) = (0, 0);
        assert_eq!(
            unsafe { sidereon_celestrak_gp_response_counts(response, &mut records, &mut rejected) },
            SidereonStatus::Ok
        );
        assert_eq!((records, rejected), (1, 0));
        let mut bytes = vec![0; source.len()];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_response_raw(
                    response,
                    false,
                    0,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(&bytes[..written], source);
        let mut equal = false;
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_record_equal(response, response, false, 0, 0, &mut equal)
            },
            SidereonStatus::Ok
        );
        assert!(equal);
        let other_source = String::from_utf8(source.to_vec())
            .unwrap()
            .replace("ISS (ZARYA)", "ISS (OTHER)");
        let mut other = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(
                    other_source.as_ptr(),
                    other_source.len(),
                    0,
                    &mut other,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_equal(response, other, false, 0, 0, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(!equal);
        unsafe { sidereon_celestrak_gp_response_free(other) };
        unsafe { sidereon_celestrak_gp_response_free(response) };
    }
}

#[cfg(test)]
mod gp_format_tests {
    use super::*;

    #[test]
    fn every_format_uses_its_wire_value() {
        let formats = [
            "TLE",
            "3LE",
            "2LE",
            "XML",
            "KVN",
            "JSON",
            "JSON-PRETTY",
            "CSV",
        ];
        for (format, expected) in formats.iter().enumerate() {
            let mut buffer = [0; 32];
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                unsafe {
                    sidereon_celestrak_gp_format_as_str(
                        format as u32,
                        buffer.as_mut_ptr(),
                        buffer.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(&buffer[..written], expected.as_bytes());
        }
        assert_eq!(
            unsafe { sidereon_celestrak_gp_format_as_str(8, ptr::null_mut(), 0, &mut 0, &mut 0) },
            SidereonStatus::InvalidArgument
        );
    }
}

#[cfg(test)]
mod gp_parser_format_tests {
    use super::*;

    #[test]
    fn all_formats_accept_independent_examples() {
        let line1 = "1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998";
        let line2 = "2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560492";
        let tle = format!("ISS\n{line1}\n{line2}\n");
        let three = format!("0 ISS\n{line1}\n{line2}\n");
        let two = format!("{line1}\n{line2}\n");
        let xml = include_str!("../tests/fixtures/omm/24876.xml");
        let kvn = include_str!("../tests/fixtures/omm/24876.kvn");
        let json = include_str!("../tests/fixtures/omm/25544.json");
        let pretty = include_str!("../tests/fixtures/omm/25544_pretty.json");
        let csv = "OBJECT_NAME,EPOCH,MEAN_MOTION,ECCENTRICITY,INCLINATION,RA_OF_ASC_NODE,ARG_OF_PERICENTER,MEAN_ANOMALY,BSTAR\nISS,2026-01-01T00:00:00,1,0,0,0,0,0,0";
        for (format, source) in [
            (0, tle.as_str()),
            (1, three.as_str()),
            (2, two.as_str()),
            (3, xml),
            (4, kvn),
            (5, json),
            (6, pretty),
            (7, csv),
        ] {
            let mut response = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_parse_celestrak_gp_response(
                        source.as_ptr(),
                        source.len(),
                        format,
                        &mut response,
                    )
                },
                SidereonStatus::Ok,
                "format {format}"
            );
            let (mut accepted, mut rejected) = (0, 0);
            assert_eq!(
                unsafe {
                    sidereon_celestrak_gp_response_counts(response, &mut accepted, &mut rejected)
                },
                SidereonStatus::Ok
            );
            assert_eq!((accepted, rejected), (1, 0), "format {format}");
            let expected = source;
            let mut raw = vec![0; source.len()];
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                unsafe {
                    sidereon_celestrak_gp_response_raw(
                        response,
                        false,
                        0,
                        raw.as_mut_ptr(),
                        raw.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(&raw[..written], expected.as_bytes(), "format {format}");
            unsafe { sidereon_celestrak_gp_response_free(response) };
        }
    }
}

#[cfg(test)]
mod gp_selector_tests {
    use super::*;

    #[test]
    fn all_query_forms_and_refusals() {
        let mut buffer = [0u8; 256];
        let (mut written, mut required) = (0, 0);
        for (kind, value, expected) in [
            (0, "active", "GROUP=active"),
            (2, "1998-067", "INTDES=1998-067"),
            (3, "ISS ZARYA", "NAME=ISS%20ZARYA"),
        ] {
            assert_eq!(
                unsafe {
                    sidereon_celestrak_gp_url(
                        kind,
                        value.as_ptr(),
                        value.len(),
                        5,
                        buffer.as_mut_ptr(),
                        buffer.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                std::str::from_utf8(&buffer[..written]).unwrap(),
                format!("https://celestrak.org/NORAD/elements/gp.php?{expected}&FORMAT=JSON")
            );
        }
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_catalog_number_url(
                    25544,
                    5,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            &buffer[..written],
            b"https://celestrak.org/NORAD/elements/gp.php?CATNR=25544&FORMAT=JSON"
        );
        for (special, value) in [(0, "GPZ"), (1, "GPZ-PLUS"), (2, "DECAYING")] {
            assert_eq!(
                unsafe {
                    sidereon_celestrak_gp_special_url(
                        special,
                        5,
                        buffer.as_mut_ptr(),
                        buffer.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                std::str::from_utf8(&buffer[..written]).unwrap(),
                format!("https://celestrak.org/NORAD/elements/gp.php?SPECIAL={value}&FORMAT=JSON")
            );
        }
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_url(
                    0,
                    b"bad group".as_ptr(),
                    9,
                    5,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        let payload: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["error"]["fields"]["selector"], "GROUP");
        assert_eq!(payload["error"]["fields"]["value"], "bad group");
        for (kind, input, selector) in [(2, "1998-67", "INTDES"), (3, " ", "NAME")] {
            assert_eq!(
                unsafe {
                    sidereon_celestrak_gp_url(
                        kind,
                        input.as_ptr(),
                        input.len(),
                        5,
                        buffer.as_mut_ptr(),
                        buffer.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::InvalidArgument
            );
            let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
            let payload: Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(payload["error"]["kind"], "invalid_celestrak_gp_selector");
            assert_eq!(payload["error"]["fields"]["selector"], selector);
            assert_eq!(payload["error"]["fields"]["value"], input);
        }
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_special_url(
                    99,
                    5,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        let payload: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["error"]["fields"]["selector"], "SPECIAL");
        assert_eq!(payload["error"]["fields"]["value"], "99");
        let mut aliased = [0u64; 2];
        let mut separate_required = 0;
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_url(
                    0,
                    aliased.as_ptr().cast(),
                    8,
                    5,
                    buffer.as_mut_ptr(),
                    buffer.len(),
                    aliased.as_mut_ptr().cast(),
                    &mut separate_required,
                )
            },
            SidereonStatus::InvalidArgument
        );
    }
}

#[cfg(test)]
mod gp_refusal_tests {
    use super::*;

    #[test]
    fn response_errors_preserve_kinds_and_locations() {
        for (body, expected) in [
            (b" \r\n".as_slice(), "empty_celestrak_gp_response"),
            (
                b"No GP data found".as_slice(),
                "celestrak_gp_data_not_found",
            ),
            (
                b"<!DOCTYPE html><title>503</title>".as_slice(),
                "celestrak_gp_html_response",
            ),
            (
                b"\n\n\nnot json".as_slice(),
                "invalid_celestrak_gp_response",
            ),
        ] {
            let mut response = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_parse_celestrak_gp_response(
                        body.as_ptr(),
                        body.len(),
                        5,
                        &mut response,
                    )
                },
                SidereonStatus::InvalidArgument
            );
            assert!(response.is_null());
            let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
            let payload: Value = serde_json::from_str(&payload).unwrap();
            assert_eq!(payload["error"]["kind"], expected);
            if expected == "invalid_celestrak_gp_response" {
                assert_eq!(payload["error"]["fields"]["line"], 4);
                assert_eq!(payload["error"]["fields"]["column"], 2);
            }
        }
        let body = b"GP data has not updated since your last successful\r\ndownload of GROUP=active at 2026-03-26 08:10:22 UTC.\r\nData is updated once every 2 hours.\r\n";
        let mut response = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(body.as_ptr(), body.len(), 0, &mut response)
            },
            SidereonStatus::InvalidArgument
        );
        let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        let payload: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["error"]["kind"], "celestrak_gp_not_modified");
        assert_eq!(payload["error"]["fields"]["query"], "GROUP=active");
        assert_eq!(
            payload["error"]["fields"]["last_successful_download"],
            "2026-03-26 08:10:22 UTC"
        );
    }
}

#[cfg(test)]
mod gp_access_tests {
    use super::*;

    #[test]
    #[allow(unused_unsafe)]
    fn all_gp_buffer_contracts() {
        macro_rules! check {
            ($f:expr) => {{
                let f = $f;
                let (mut written, mut required) = (usize::MAX, 0);
                assert_eq!(
                    unsafe { f(ptr::null_mut(), 0, &mut written, &mut required) },
                    SidereonStatus::Ok
                );
                assert_eq!(written, 0);
                assert!(required > 1);
                let expected = required;
                let mut tiny = [0u8; 1];
                assert_eq!(
                    unsafe { f(tiny.as_mut_ptr(), tiny.len(), &mut written, &mut required) },
                    SidereonStatus::InvalidArgument
                );
                assert_eq!((written, required), (0, expected));
            }};
        }
        check!(sidereon_celestrak_gp_source_entry);
        check!(sidereon_navcen_source_entry);
        check!(sidereon_navcen_constellation_url);
        check!(sidereon_data_allowed_hosts);
        check!(|o, l, w, r| unsafe { sidereon_celestrak_group(0, o, l, w, r) });
        check!(|o, l, w, r| unsafe { sidereon_celestrak_constellation_url(0, 5, o, l, w, r) });
        check!(|o, l, w, r| unsafe {
            sidereon_celestrak_gp_url(0, b"active".as_ptr(), 6, 5, o, l, w, r)
        });
        check!(|o, l, w, r| unsafe {
            sidereon_celestrak_gp_catalog_number_url(25544, 5, o, l, w, r)
        });
        check!(|o, l, w, r| unsafe { sidereon_celestrak_gp_special_url(1, 5, o, l, w, r) });
        check!(|o, l, w, r| unsafe { sidereon_celestrak_gp_format_as_str(5, o, l, w, r) });
        check!(|o, l, w, r| unsafe { sidereon_celestrak_gp_special_as_str(1, o, l, w, r) });
        let body = b"ISS\n1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998\n2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560492\n";
        let mut response = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(body.as_ptr(), body.len(), 0, &mut response)
            },
            SidereonStatus::Ok
        );
        check!(|o, l, w, r| unsafe {
            sidereon_celestrak_gp_response_raw(response, false, 0, o, l, w, r)
        });
        check!(|o, l, w, r| unsafe {
            sidereon_celestrak_gp_response_record_json(response, false, 0, o, l, w, r)
        });
        let mut omm = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_omm(response, 0, &mut omm) },
            SidereonStatus::Ok
        );
        check!(|o, l, w, r| unsafe { crate::omm::sidereon_omm_to_kvn_lenient(omm, o, l, w, r) });
        check!(|o, l, w, r| unsafe { crate::omm::sidereon_omm_to_xml_lenient(omm, o, l, w, r) });
        unsafe {
            crate::omm::sidereon_omm_free(omm);
            sidereon_celestrak_gp_response_free(response);
        }
    }

    #[test]
    fn source_entries_and_host_catalog() {
        let mut out = [0u8; 2048];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_source_entry(
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let source: Value = serde_json::from_slice(&out[..written]).unwrap();
        assert_eq!(
            source,
            serde_json::json!({"protocol":"https", "host":"celestrak.org", "root_url":"https://celestrak.org/NORAD/elements/gp.php"})
        );
        assert_eq!(
            unsafe {
                sidereon_navcen_source_entry(
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let source: Value = serde_json::from_slice(&out[..written]).unwrap();
        assert_eq!(
            source,
            serde_json::json!({"protocol":"https", "host":"www.navcen.uscg.gov", "root_url":"https://www.navcen.uscg.gov/gps-constellation"})
        );
        assert_eq!(
            unsafe {
                sidereon_data_allowed_hosts(
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let hosts: Vec<String> = serde_json::from_slice(&out[..written]).unwrap();
        assert_eq!(
            hosts,
            [
                "www.aiub.unibe.ch",
                "download.aiub.unibe.ch",
                "zhw-b.s3.cloud.switch.ch",
                "navigation-office.esa.int",
                "isdc-data.gfz.de",
                "igs.bkg.bund.de",
                "igs.gnsswhu.cn",
                "s3.amazonaws.com",
                "celestrak.org",
                "cddis.nasa.gov",
                "urs.earthdata.nasa.gov",
                "www.navcen.uscg.gov",
                "datacenter.iers.org",
                "hpiers.obspm.fr",
                "maia.usno.navy.mil",
                "data.iana.org",
            ]
        );
        assert_eq!(
            unsafe {
                sidereon_celestrak_group(
                    super::super::SidereonGnssSystem::Sbas as u32,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(&out[..written], b"sbas");
        assert_eq!(
            unsafe {
                sidereon_celestrak_constellation_url(
                    super::super::SidereonGnssSystem::Sbas as u32,
                    5,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            &out[..written],
            b"https://celestrak.org/NORAD/elements/gp.php?GROUP=sbas&FORMAT=JSON"
        );
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_special_as_str(
                    1,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(&out[..written], b"GPZ-PLUS");
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_special_as_str(
                    42,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
    }

    #[test]
    fn rejected_record_retains_raw_and_typed_reason() {
        let body = b"1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998\n2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560493\n";
        let mut response = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(body.as_ptr(), body.len(), 2, &mut response)
            },
            SidereonStatus::Ok
        );
        let (mut accepted, mut rejected) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_response_counts(response, &mut accepted, &mut rejected)
            },
            SidereonStatus::Ok
        );
        assert_eq!((accepted, rejected), (0, 1));
        let mut out = [0u8; 1024];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_response_raw(
                    response,
                    true,
                    0,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(&out[..written], body);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_response_record_json(
                    response,
                    true,
                    0,
                    out.as_mut_ptr(),
                    out.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let value: Value = serde_json::from_slice(&out[..written]).unwrap();
        assert_eq!(value["record_index"], 1);
        assert_eq!(value["line_number"], 2);
        assert_eq!(value["reason"]["kind"], "tle");
        assert_eq!(value["reason"]["cause"]["kind"], "checksum_mismatch");
        assert_eq!(value["reason"]["cause"]["fields"]["line_label"], "line 2");
        assert_eq!(value["reason"]["cause"]["fields"]["expected"], 3);
        assert_eq!(value["reason"]["cause"]["fields"]["computed"], 2);
        unsafe { sidereon_celestrak_gp_response_free(response) };
    }

    #[test]
    fn conversion_errors_preserve_nested_causes() {
        let body = b"ISS\n1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998\n2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560492\n";
        let mut response = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(body.as_ptr(), body.len(), 0, &mut response)
            },
            SidereonStatus::Ok
        );
        if let core_data::CelestrakGpPayload::Tle(record) =
            &mut unsafe { &mut *response }.inner.records[0].payload
        {
            record.elements.epoch_day_of_year = -1.0;
        } else {
            panic!("expected TLE");
        }
        let mut omm = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_omm(response, 0, &mut omm) },
            SidereonStatus::InvalidArgument
        );
        let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        let payload: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["error"]["kind"], "tle");
        assert_eq!(payload["error"]["fields"]["cause"]["kind"], "invalid_field");
        assert_eq!(
            payload["error"]["fields"]["cause"]["fields"]["field"],
            "epoch_day_of_year"
        );
        let mut elements = crate::omm::SidereonOmmElementSet::default();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_element_set(response, 0, &mut elements) },
            SidereonStatus::InvalidArgument
        );
        let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        let payload: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["error"]["kind"], "tle");
        assert_eq!(
            payload["error"]["fields"]["cause"]["fields"]["field"],
            "epoch_day_of_year"
        );
        unsafe { sidereon_celestrak_gp_response_free(response) };
        let json = include_bytes!("../tests/fixtures/omm/25544.json");
        let mut response = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(json.as_ptr(), json.len(), 5, &mut response)
            },
            SidereonStatus::Ok
        );
        if let core_data::CelestrakGpPayload::Omm(record) =
            &mut unsafe { &mut *response }.inner.records[0].payload
        {
            record.ref_frame = Some("ICRF".into());
        } else {
            panic!("expected OMM");
        }
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_element_set(response, 0, &mut elements) },
            SidereonStatus::InvalidArgument
        );
        let (_, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        let payload: Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(payload["error"]["kind"], "omm");
        assert_eq!(
            payload["error"]["fields"]["cause"]["kind"],
            "incompatible_metadata"
        );
        assert_eq!(
            payload["error"]["fields"]["cause"]["fields"]["field"],
            "REF_FRAME"
        );
        assert_eq!(
            payload["error"]["fields"]["cause"]["fields"]["value"],
            "ICRF"
        );
        unsafe { sidereon_celestrak_gp_response_free(response) };
    }

    #[test]
    fn accepted_record_payload_and_conversions() {
        let body = b"ISS (ZARYA)\n1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998\n2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560492\n";
        let mut response = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(body.as_ptr(), body.len(), 0, &mut response)
            },
            SidereonStatus::Ok
        );
        let mut bytes = [0u8; 2048];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_response_record_json(
                    response,
                    false,
                    0,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let record: Value = serde_json::from_slice(&bytes[..written]).unwrap();
        assert_eq!(record["record_index"], 1);
        assert_eq!(record["line_number"], 1);
        assert_eq!(record["object_name"], "ISS (ZARYA)");
        assert_eq!(record["payload"]["kind"], "tle");
        assert_eq!(record["payload"]["bstar_text"], " 16420-3");
        assert_eq!(record["payload"]["mean_motion_double_dot_text"], " 00000+0");
        assert_eq!(
            record["payload"]["checksum_warnings"],
            serde_json::json!([])
        );
        let mut equal = false;
        assert_eq!(
            unsafe { sidereon_celestrak_gp_response_equal(response, response, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(equal);
        let json = include_str!("../tests/fixtures/omm/25544.json");
        let mut other = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(json.as_ptr(), json.len(), 5, &mut other)
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_celestrak_gp_response_equal(response, other, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(!equal);
        assert_eq!(
            unsafe { sidereon_celestrak_gp_payload_equal(response, response, 0, 0, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(equal);
        assert_eq!(
            unsafe { sidereon_celestrak_gp_payload_equal(response, other, 0, 0, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(!equal);
        assert_eq!(
            unsafe { sidereon_celestrak_tle_record_equal(response, response, 0, 0, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(equal);
        assert_eq!(
            unsafe { sidereon_celestrak_tle_record_equal(response, other, 0, 0, &mut equal) },
            SidereonStatus::InvalidArgument
        );
        let other_tle_body = b"POISK\n1 36086U 09060A   26095.55331950  .00008543  00000+0  16420-3 0  9996\n2 36086  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560226\n";
        let mut other_tle = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_parse_celestrak_gp_response(
                    other_tle_body.as_ptr(),
                    other_tle_body.len(),
                    0,
                    &mut other_tle,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_celestrak_tle_record_equal(response, other_tle, 0, 0, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(!equal);
        unsafe { sidereon_celestrak_gp_response_free(other_tle) };
        let mut wrong_tle = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_tle(other, 0, 0, 0, &mut wrong_tle) },
            SidereonStatus::InvalidArgument
        );
        assert!(wrong_tle.is_null());
        unsafe { sidereon_celestrak_gp_response_free(other) };
        let mut tle = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_tle(response, 0, 0, 0, &mut tle) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { &*tle }.satellite.line1(),
            "1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998"
        );
        assert_eq!(
            unsafe { &*tle }.satellite.line2(),
            "2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560492"
        );
        let line1 = std::ffi::CString::new(
            "1 25544U 98067A   26095.55331950  .00008543  00000+0  16420-3 0  9998",
        )
        .unwrap();
        let line2 = std::ffi::CString::new(
            "2 25544  51.6328 299.5432 0006351 274.8255  85.2008 15.48786980560492",
        )
        .unwrap();
        let mut direct = ptr::null_mut();
        assert_eq!(
            unsafe {
                crate::tle::sidereon_tle_load_with_policy(
                    line1.as_ptr(),
                    line2.as_ptr(),
                    0,
                    0,
                    &mut direct,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(unsafe { &*tle }.elements, unsafe { &*direct }.elements);
        let actual = unsafe { &*tle }
            .satellite
            .propagate(sidereon_core::astro::sgp4::MinutesSinceEpoch(10.0))
            .unwrap();
        let expected = unsafe { &*direct }
            .satellite
            .propagate(sidereon_core::astro::sgp4::MinutesSinceEpoch(10.0))
            .unwrap();
        assert_eq!(actual.position, expected.position);
        unsafe { crate::tle::sidereon_tle_free(direct) };
        let mut elements = crate::omm::SidereonOmmElementSet::default();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_element_set(response, 0, &mut elements) },
            SidereonStatus::Ok
        );
        assert_eq!(elements.catalog_number, 25544);
        assert_eq!(elements.mean_motion_rev_per_day, 15.48786980);
        assert_eq!(elements.epoch_whole, 2461135.5);
        assert_eq!(elements.epoch_fraction, 0.5533195);
        assert_eq!(elements.bstar, 0.00016420);
        assert!(elements.mean_motion_dot_present);
        assert_eq!(elements.mean_motion_dot, 0.00008543);
        assert!(elements.mean_motion_double_dot_present);
        assert_eq!(elements.mean_motion_double_dot, 0.0);
        assert_eq!(elements.eccentricity, 0.0006351);
        assert_eq!(elements.argument_of_perigee_deg, 274.8255);
        assert_eq!(elements.inclination_deg, 51.6328);
        assert_eq!(elements.mean_anomaly_deg, 85.2008);
        assert_eq!(elements.right_ascension_deg, 299.5432);
        assert!(elements.catalog_number_present);
        assert!(!elements.omm_epoch_days_present);
        assert_eq!(elements.omm_epoch_days, 0.0);
        let mut omm = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_omm(response, 0, &mut omm) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { &*omm }.inner.object_name.as_deref(),
            Some("ISS (ZARYA)")
        );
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
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_tle(response, 1, 0, 0, &mut ptr::null_mut()) },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_response_raw(
                    response,
                    false,
                    1,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_response_record_json(
                    response,
                    false,
                    1,
                    bytes.as_mut_ptr(),
                    bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_element_set(response, 1, &mut elements) },
            SidereonStatus::InvalidArgument
        );
        let mut missing_omm = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_omm(response, 1, &mut missing_omm) },
            SidereonStatus::InvalidArgument
        );
        assert!(missing_omm.is_null());
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_record_equal(response, response, false, 1, 0, &mut equal)
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_celestrak_gp_payload_equal(response, response, 1, 0, &mut equal) },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe { sidereon_celestrak_tle_record_equal(response, response, 1, 0, &mut equal) },
            SidereonStatus::InvalidArgument
        );
        unsafe {
            crate::tle::sidereon_tle_free(tle);
            crate::omm::sidereon_omm_free(omm);
            sidereon_celestrak_gp_response_free(response);
        }
    }
}

#[cfg(test)]
mod gp_reason_tests {
    use super::*;

    #[test]
    fn rejected_reason_variants_keep_details() {
        use core_data::{
            CelestrakGpRejectedRecord as R, CelestrakGpRejectionReason as E,
            CelestrakGpStructuralError as S,
        };
        use sidereon_core::astro::omm::OmmError;
        let reasons = [
            (
                E::Omm(OmmError::MissingField("EPOCH")),
                serde_json::json!({"kind":"omm", "cause":{"kind":"missing_field", "fields":{"field":"EPOCH"}}}),
            ),
            (
                E::Structural(S::UnexpectedContent),
                serde_json::json!({"kind":"unexpected_content"}),
            ),
            (
                E::Structural(S::IncompleteRecord),
                serde_json::json!({"kind":"incomplete_record"}),
            ),
            (
                E::Structural(S::InvalidTleStructure),
                serde_json::json!({"kind":"invalid_tle_structure"}),
            ),
            (
                E::Structural(S::InvalidElementSet(
                    sidereon_core::astro::sgp4::Error::InvalidTle("bad element".into()),
                )),
                serde_json::json!({"kind":"invalid_element_set", "cause":{"kind":"invalid_tle", "fields":{"message":"bad element"}}}),
            ),
        ];
        for (reason, expected) in reasons {
            let response = SidereonCelestrakGpResponse {
                inner: core_data::CelestrakGpResponse {
                    records: vec![],
                    rejected: vec![R {
                        record_index: 7,
                        line_number: Some(9),
                        reason,
                        raw: "bad\r\n".into(),
                    }],
                },
            };
            let mut bytes = [0; 1024];
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                unsafe {
                    sidereon_celestrak_gp_response_record_json(
                        &response,
                        true,
                        0,
                        bytes.as_mut_ptr(),
                        bytes.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            let value: Value = serde_json::from_slice(&bytes[..written]).unwrap();
            assert_eq!(value["record_index"], 7);
            assert_eq!(value["line_number"], 9);
            assert_eq!(value["reason"], expected);
        }
    }
}

#[cfg(test)]
mod gp_reason_equality_tests {
    use super::*;

    #[test]
    fn rejection_and_structural_equality_use_core_values() {
        use core_data::{
            CelestrakGpRejectedRecord as R, CelestrakGpRejectionReason as E,
            CelestrakGpStructuralError as S,
        };
        let response = SidereonCelestrakGpResponse {
            inner: core_data::CelestrakGpResponse {
                records: vec![],
                rejected: vec![
                    R {
                        record_index: 1,
                        line_number: Some(1),
                        reason: E::Structural(S::IncompleteRecord),
                        raw: "a".into(),
                    },
                    R {
                        record_index: 2,
                        line_number: Some(2),
                        reason: E::Structural(S::UnexpectedContent),
                        raw: "b".into(),
                    },
                    R {
                        record_index: 3,
                        line_number: Some(3),
                        reason: E::Omm(sidereon_core::astro::omm::OmmError::MissingField("EPOCH")),
                        raw: "c".into(),
                    },
                ],
            },
        };
        let mut equal = false;
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_rejection_reason_equal(&response, &response, 0, 0, &mut equal)
            },
            SidereonStatus::Ok
        );
        assert!(equal);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_rejection_reason_equal(&response, &response, 0, 1, &mut equal)
            },
            SidereonStatus::Ok
        );
        assert!(!equal);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_structural_error_equal(&response, &response, 0, 0, &mut equal)
            },
            SidereonStatus::Ok
        );
        assert!(equal);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_structural_error_equal(&response, &response, 0, 1, &mut equal)
            },
            SidereonStatus::Ok
        );
        assert!(!equal);
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_structural_error_equal(&response, &response, 0, 2, &mut equal)
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            unsafe {
                sidereon_celestrak_gp_rejection_reason_equal(&response, &response, 0, 3, &mut equal)
            },
            SidereonStatus::InvalidArgument
        );
    }
}

#[cfg(test)]
mod output_reset_tests {
    use super::*;

    #[test]
    fn failed_response_outputs_are_cleared() {
        let mut response = std::ptr::dangling_mut();
        assert_eq!(
            unsafe { sidereon_parse_celestrak_gp_response(ptr::null(), 0, 99, &mut response) },
            SidereonStatus::InvalidArgument
        );
        assert!(response.is_null());
        let mut omm = std::ptr::dangling_mut();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_to_omm(ptr::null(), 0, &mut omm) },
            SidereonStatus::NullPointer
        );
        assert!(omm.is_null());
        let mut tle = std::ptr::dangling_mut();
        assert_eq!(
            unsafe { sidereon_celestrak_gp_record_tle(ptr::null(), 0, 0, 0, &mut tle) },
            SidereonStatus::NullPointer
        );
        assert!(tle.is_null());
    }
}

/// Resolve an Earth-orientation product by catalog code. The JSON record
/// carries its filename, archive URL and cache-relative path.
#[no_mangle]
pub unsafe extern "C" fn sidereon_data_earth_orientation_product_json(
    code: *const c_char,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_data_earth_orientation_product_json";
    clear_outputs!([out_written, out_required; out => len], [], [crate::text_ranges(64, [code])]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let code = c_try!(parse_bounded_c_string(OP, "code", code, 64));
        let product: core_data::EarthOrientationProduct =
            c_try!(code.parse().map_err(|error| map_catalog_error(OP, error)));
        let value = serde_json::json!({
            "code": product.code(),
            "filename": core_data::earth_orientation_filename(product),
            "archive_url": core_data::earth_orientation_archive_url(product),
            "cache_relpath": core_data::earth_orientation_cache_relpath(product),
        })
        .to_string();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            value.as_bytes(),
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[test]
fn data_earth_orientation_product_json_matches_engine_catalog() {
    use core_data::EarthOrientationProduct as P;
    let products = [
        P::Finals2000AAll,
        P::Finals2000ADaily,
        P::FinalsAll,
        P::Eop20C04,
        P::Eop14C04,
        P::IersLeapSecondsList,
        P::IanaLeapSecondsList,
        P::IersLeapSecondDat,
        P::UsnoTaiUtcDat,
    ];
    let mut buf = [0u8; 512];
    let (mut written, mut required) = (0, 0);
    unsafe {
        for product in products {
            let code = std::ffi::CString::new(product.code()).unwrap();
            assert_eq!(
                sidereon_data_earth_orientation_product_json(
                    code.as_ptr(),
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, required);
            let parsed: serde_json::Value = serde_json::from_slice(&buf[..written]).unwrap();
            assert_eq!(parsed["code"], product.code());
            assert_eq!(
                parsed["filename"],
                core_data::earth_orientation_filename(product)
            );
            assert_eq!(
                parsed["archive_url"],
                core_data::earth_orientation_archive_url(product)
            );
            assert_eq!(
                parsed["cache_relpath"],
                core_data::earth_orientation_cache_relpath(product)
            );
        }
        assert_eq!(
            sidereon_data_earth_orientation_product_json(
                c"no_such_product".as_ptr(),
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 0));
        let expected_err = "no_such_product"
            .parse::<core_data::EarthOrientationProduct>()
            .unwrap_err();
        let (info, payload) = crate::engine_error::snapshot_engine_error_for_test().unwrap();
        assert_eq!(info.family, SidereonEngineErrorFamily::Catalog);
        let detail: serde_json::Value = serde_json::from_str(&payload).unwrap();
        assert_eq!(detail["error"], data_catalog_error_value(&expected_err));
        assert_eq!(detail["error"]["kind"], "unknown_product_type");
        assert_eq!(detail["error"]["fields"]["product_type"], "no_such_product");
        assert_eq!(
            sidereon_data_earth_orientation_product_json(
                ptr::null(),
                buf.as_mut_ptr(),
                buf.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::NullPointer
        );
        assert_eq!((written, required), (0, 0));
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());
    }
}
