//! Decisions of a product fetch: which address a request or redirect may go
//! to, how an ordered source list ends, how a center that contributes nothing
//! is described, and which issue several centers have in common.
//!
//! Nothing here sends a request or reads a file. The caller owns transport,
//! credentials and cache, and asks `sidereon_core::acquisition` at each step.

use std::ffi::c_char;
use std::ptr;

use serde_json::json;
use sidereon_core::acquisition::{
    self as core_acquisition, AcquisitionFailure, AcquisitionFailureKind, CandidateAttempt,
    CandidateWalkStep, CenterAbsenceReason, CenterFailurePolicy, CenterIssueOutcome,
    CommonIssueError, CommonIssuePlan, CommonIssueRequirement, CommonIssueStep,
    ProductCredentialScope, ProductRequestRefusal, ProductRequestTarget, ProductSourceAction,
    ProductSourceOutcome, ProductSourceSummary, TransportFailureKind,
};
use sidereon_core::data::{AnalysisCenter, ProductDate, ProductDateTime, UltraIssue};

use super::data_distribution::{
    center_from_c, data_catalog_error_value, fixed_text, fixed_text_from_c, invalid_discriminant,
    map_catalog_error, source_from_c, ANALYSIS_CENTER_C_BYTES, PRODUCT_TOKEN_C_BYTES,
};
use super::{
    copy_prefix_to_c, extra_invalid_arg, free_boxed, init_copy_counts, require_mut, require_out,
    require_ref, require_slice, write_boxed_handle, SidereonStatus,
};
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};

/// Number of redirects that are followed for one product request.
pub const SIDEREON_MAX_PRODUCT_REDIRECTS: u8 = 8;

const _: () = assert!(SIDEREON_MAX_PRODUCT_REDIRECTS == core_acquisition::MAX_PRODUCT_REDIRECTS);

/// Requests for one product address, the first one included, where the caller
/// states no other number.
pub const SIDEREON_DEFAULT_PRODUCT_REQUEST_ATTEMPTS: u8 = 3;
/// Largest number of requests for one product address a caller may state.
pub const SIDEREON_MAX_PRODUCT_REQUEST_ATTEMPTS: u8 = 32;
/// Wait before the second request, milliseconds. Doubles before each further one.
pub const SIDEREON_DEFAULT_PRODUCT_RETRY_WAIT_MS: u64 = 500;
/// Longest time without a byte before a request is given up, milliseconds.
pub const SIDEREON_DEFAULT_PRODUCT_STALL_TIMEOUT_MS: u64 = 30_000;
/// Longest time for the download of one address, with all its attempts, redirects
/// and waits, milliseconds.
pub const SIDEREON_DEFAULT_PRODUCT_TOTAL_TIMEOUT_MS: u64 = 900_000;
/// Longest wait for the lock of an exact-cache entry, milliseconds.
pub const SIDEREON_DEFAULT_EXACT_CACHE_LOCK_TIMEOUT_MS: u64 = 1_800_000;

const _: () = {
    assert!(
        SIDEREON_DEFAULT_PRODUCT_REQUEST_ATTEMPTS
            == core_acquisition::DEFAULT_PRODUCT_REQUEST_ATTEMPTS
    );
    assert!(
        SIDEREON_MAX_PRODUCT_REQUEST_ATTEMPTS == core_acquisition::MAX_PRODUCT_REQUEST_ATTEMPTS
    );
    assert!(
        SIDEREON_DEFAULT_PRODUCT_RETRY_WAIT_MS as u128
            == core_acquisition::DEFAULT_PRODUCT_RETRY_WAIT.as_millis()
    );
    assert!(
        SIDEREON_DEFAULT_PRODUCT_STALL_TIMEOUT_MS as u128
            == core_acquisition::DEFAULT_PRODUCT_STALL_TIMEOUT.as_millis()
    );
    assert!(
        SIDEREON_DEFAULT_PRODUCT_TOTAL_TIMEOUT_MS as u128
            == core_acquisition::DEFAULT_PRODUCT_TOTAL_TIMEOUT.as_millis()
    );
    assert!(
        SIDEREON_DEFAULT_EXACT_CACHE_LOCK_TIMEOUT_MS as u128
            == core_acquisition::DEFAULT_EXACT_CACHE_LOCK_TIMEOUT.as_millis()
    );
};

/// Whether a request that ended with the HTTP status `status` is worth repeating.
#[no_mangle]
pub extern "C" fn sidereon_is_retryable_product_status(status: u16) -> bool {
    core_acquisition::is_retryable_product_status(status)
}

/// Which credentials a request to a checked address may carry. Build the
/// headers of every request anew from this value; nothing is carried over from
/// the request before a redirect.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductCredentialScope {
    /// No credential.
    None = 0,
    /// NASA CDDIS archive: a bearer token, if the caller has one. Never a user
    /// name and password.
    EarthdataArchive = 1,
    /// Earthdata Login: a bearer token, or without a token the user name and
    /// password.
    EarthdataLogin = 2,
}

/// Why an address is not requested.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductRequestRefusal {
    /// The address was not refused, or the call failed before it was checked.
    None = 0,
    /// The value is empty, is not a URL or URL reference, or holds a space, a
    /// control character, a backslash or a non-ASCII character.
    MalformedUrl = 1,
    /// The scheme is neither `http` nor `https`.
    UnsupportedScheme = 2,
    /// The address is `http` where that is not changed to `https`.
    InsecureScheme = 3,
    /// The address holds user information.
    UserInfo = 4,
    /// The port is not allowed.
    Port = 5,
    /// The host is not allowed for the source.
    Host = 6,
    /// SIDEREON_MAX_PRODUCT_REDIRECTS redirects were followed already.
    TooManyRedirects = 7,
    /// A reason introduced by a later engine version; the error text names it.
    Other = 999,
}

/// A checked address. Create with sidereon_product_request_target or
/// sidereon_resolve_product_redirect and release with
/// sidereon_product_request_target_free.
pub struct SidereonProductRequestTarget {
    inner: ProductRequestTarget,
}

/// Properties of a checked address.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonProductRequestTargetInfo {
    /// One of SidereonProductCredentialScope_*.
    pub credentials: u32,
    /// Whether the redirect named `http` and was changed to `https`.
    pub upgraded_from_http: bool,
    /// Byte length of the URL.
    pub url_len: usize,
    /// Byte length of the host.
    pub host_len: usize,
}

/// How the attempt at one source of a catalog fetch ended without a product.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductSourceOutcome {
    /// The source does not have the product (yet).
    NotPublished = 0,
    /// The cache does not hold the product and network access was not allowed.
    OfflineMiss = 1,
    /// The source has withdrawn the product or its location for good.
    Retired = 2,
    /// The catalog has no location for the product at this source.
    NotCarried = 3,
    /// The source could not be used now: timeout, connection failure, or HTTP
    /// status 408, 429 or 5xx.
    Unavailable = 4,
    /// The attempt must not be covered up by another source: wrong checksum or
    /// content, refused redirect, an HTTP status that no other outcome names, or any
    /// other failure that is not one of the archive's availability. It stops the
    /// list, but not every walk over candidates; see sidereon_candidate_walk_step.
    Rejected = 5,
    /// The login at the source failed: HTTP status 401 or 403 of a source that
    /// takes credentials, missing or unreadable credentials, or a web page from
    /// the login host in the place of the product. It stops the list as
    /// `Rejected` does, but not a walk over candidates; see
    /// sidereon_candidate_walk_step.
    LoginFailed = 6,
    /// The caller's own cache cannot be read, locked or written. It says nothing
    /// about the source, stops the list and ends every walk.
    CacheFailed = 7,
}

/// What a catalog fetch does after a source gave no product.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductSourceAction {
    /// Ask the next source of the list.
    Continue = 0,
    /// End the fetch with the error of this source.
    Stop = 1,
}

/// Kind of a SidereonProductSourceSummary.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonProductSourceSummaryKind {
    /// The list of attempts was empty.
    None = 0,
    /// The product is not there; no source failed.
    Absent = 1,
    /// The fetch failed with the error of the attempt named by `attempt`.
    Failed = 2,
}

/// Result of a catalog fetch in which no source gave the product.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonProductSourceSummary {
    /// One of SidereonProductSourceSummaryKind_*.
    pub kind: u32,
    /// Zero-based position of the deciding attempt for `Failed`, else 0.
    pub attempt: usize,
}

/// Why the attempt at one source gave no product.
/// sidereon_acquisition_failure_kind_code gives the name that fetch reports use.
/// The reason of an absent center has the same name.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonAcquisitionFailureKind {
    /// HTTP status 401 and no credentials were stated, or the stated ones have no
    /// entry for the login host.
    AuthenticationRequired = 0,
    /// HTTP status 401 although credentials were stated, or the stated ones could
    /// not be read.
    AuthenticationFailed = 1,
    /// HTTP status 403.
    AuthorizationDenied = 2,
    /// The source does not have the product (yet): HTTP status 404 or FTP 550.
    ProductNotPublished = 3,
    /// The source has withdrawn the product or its location: HTTP status 410.
    RetiredEndpoint = 4,
    /// A redirect was refused.
    RedirectPolicyFailure = 5,
    /// The address cannot be requested.
    MalformedUrl = 6,
    /// No usable answer, see SidereonTransportFailureKind.
    Transport = 7,
    /// The HTTP client of the caller failed or gave no valid answer.
    HttpClient = 8,
    /// Any other HTTP status from 100 to 599.
    HttpStatus = 9,
    /// The content type is that of a web page and not of a product.
    InvalidContentType = 10,
    /// The body is an error page and not a product.
    ErrorDocument = 11,
    /// The body does not have the length that the header states.
    ContentLengthMismatch = 12,
    /// The archive or the product is larger than the limit of the caller.
    DownloadSizeExceeded = 13,
    /// The bytes do not have the expected checksum.
    ChecksumMismatch = 14,
    /// The archive cannot be decompressed.
    Decompression = 15,
    /// The content is not the requested product.
    ProductValidation = 16,
    /// An entry of the cache or a local file cannot be read.
    CacheRead = 17,
    /// An entry of the cache cannot be locked or written.
    CacheWrite = 18,
    /// The cache does not hold the product and network access was not allowed.
    OfflineCacheMiss = 19,
    /// The catalog has no location for the product at this source.
    UnsupportedDistribution = 20,
    /// Any other failure. A report states its detail as text.
    Unclassified = 21,
}

/// Why a request got no usable answer.
/// sidereon_transport_failure_kind_code gives the `detail` of a
/// `transport_failure` in fetch reports.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonTransportFailureKind {
    /// No data within the time limit.
    Timeout = 0,
    /// The connection could not be made or ended early, or an FTP server gave a
    /// reply below 500 that is no success.
    Connection = 1,
    /// An FTP server refused for good, with a reply from 500 other than the 550
    /// for a missing file.
    FtpRefused = 2,
    /// The answer had a number that is no HTTP status from 100 to 599.
    InvalidStatus = 3,
    /// Any other failure of the transport.
    Other = 4,
}

/// One attempt of a walk over candidates.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonCandidateAttempt {
    /// Zero-based position of the candidate, newest first.
    pub candidate: usize,
    /// Zero-based position of the source in the list of the caller.
    pub source: usize,
    /// Whether the source gave the product. `outcome` is not read then.
    pub delivered: bool,
    /// How the attempt ended without the product, one of
    /// SidereonProductSourceOutcome_*.
    pub outcome: u32,
}

/// Kind of a SidereonCandidateWalkStep.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonCandidateWalkStepKind {
    /// Ask `source` for `candidate`.
    Ask = 0,
    /// The walk ends with the attempt named by `attempt`, which is the result: a
    /// rejected one or a failure of the cache that ends it at once, else the first
    /// failure, else the first attempt for a candidate that no source carries.
    Stopped = 1,
    /// There is no further candidate. In a walk without a delivery no product was
    /// found: with `has_attempt` the result is the failure of the attempt
    /// named by `attempt`, the first one; without it no source failed and the
    /// product is absent.
    Exhausted = 2,
}

/// What a walk over candidates does next. Numbers are zero where the kind has no
/// such value.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonCandidateWalkStep {
    /// One of SidereonCandidateWalkStepKind_*.
    pub kind: u32,
    /// Zero-based position of the candidate to ask for.
    pub candidate: usize,
    /// Zero-based position of the source to ask.
    pub source: usize,
    /// Whether `attempt` names an attempt.
    pub has_attempt: bool,
    /// Zero-based position of the attempt that is the result.
    pub attempt: usize,
}

/// What a fetch over several centers does when one center fails. A center
/// whose product is not there never stops the fetch; see
/// sidereon_center_absence_reason_is_failure. A failure of the caller's own cache
/// is not one of a center and ends the fetch with either value; see
/// sidereon_acquisition_failure_kind_is_own_host.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonCenterFailurePolicy {
    /// The first failure ends the whole fetch with its error.
    Stop = 0,
    /// The failed center is recorded with its reason and the others go on.
    Record = 1,
}

/// Why one center contributes nothing to a combined product.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonCenterAbsenceReason {
    /// The catalog names no candidate for the center and date.
    NoCandidate = 0,
    /// The center has no cataloged naming convention for the date.
    CatalogUnavailable = 1,
    /// The cache does not hold the product and network access was not allowed.
    OfflineCacheMiss = 2,
    /// The archive does not have the product.
    ProductNotPublished = 3,
    /// The bytes do not have the expected checksum.
    ChecksumMismatch = 4,
    /// The archive answered with an HTTP error status that no other reason names.
    HttpStatus = 5,
    /// Any other failure. A report states its detail as text.
    Unclassified = 6,
    /// The archive asked for a login and no credentials were stated.
    AuthenticationRequired = 7,
    /// The login was refused, or its credentials could not be read.
    AuthenticationFailed = 8,
    /// The archive answered with HTTP status 403.
    AuthorizationDenied = 9,
    /// The archive has withdrawn the product or its location.
    RetiredEndpoint = 10,
    /// A redirect of the archive was refused.
    RedirectPolicyFailure = 11,
    /// The address of the product cannot be requested.
    MalformedUrl = 12,
    /// No usable answer: timeout, failed connection or a refusal of an FTP server.
    Transport = 13,
    /// The HTTP client of the caller failed or gave no valid answer.
    HttpClient = 14,
    /// The content type is that of a web page and not of a product.
    InvalidContentType = 15,
    /// The body is an error page and not a product.
    ErrorDocument = 16,
    /// The body does not have the length that the header states.
    ContentLengthMismatch = 17,
    /// The archive or the product is larger than the limit of the caller.
    DownloadSizeExceeded = 18,
    /// The archive cannot be decompressed.
    Decompression = 19,
    /// The content is not the requested product.
    ProductValidation = 20,
    /// The catalog has no location for the product at the listed sources.
    UnsupportedDistribution = 21,
}

/// How many of the centers must have an issue for it to be selected.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonCommonIssueRequirement {
    /// Every center with issues that has not failed.
    All = 0,
    /// At least the stated number of centers with issues.
    AtLeast = 1,
}

/// Result of asking one center for one issue.
/// With sidereon_candidate_walk_step over the sources of the center, `Exhausted` is
/// `Absent`, also if a source failed, and `Stopped` is `Failed`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonCenterIssueOutcome {
    /// The center has the issue.
    Available = 0,
    /// The center does not have the issue.
    Absent = 1,
    /// Asking failed. The center leaves the plan for every issue.
    Failed = 2,
}

/// Kind of a SidereonCommonIssueStep.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonCommonIssueStepKind {
    /// Ask `center` for `issue` and record the outcome.
    Probe = 0,
    /// `issue` meets the requirement. Every remaining center that catalogs it
    /// has been asked.
    Selected = 1,
    /// No issue can meet the requirement.
    Exhausted = 2,
}

/// Date and issue time of a product of a center whose catalog entry lists
/// issues: the ultra-rapid centers and the near-real-time center `wum_nrt`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonUltraIssue {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    /// Null-terminated `HHMM` issue time.
    pub issue: [c_char; PRODUCT_TOKEN_C_BYTES],
}

/// Null-terminated code of an analysis center.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAnalysisCenterCode {
    pub code: [c_char; ANALYSIS_CENTER_C_BYTES],
}

/// Next step of a SidereonCommonIssuePlan. Texts are empty and numbers zero
/// where the kind has no such value.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCommonIssueStep {
    /// One of SidereonCommonIssueStepKind_*.
    pub kind: u32,
    /// Center to ask, for `Probe`.
    pub center: SidereonAnalysisCenterCode,
    /// Issue to ask for, or the selected issue.
    pub issue: SidereonUltraIssue,
    /// Number of centers that have the selected issue. Read them with
    /// sidereon_common_issue_plan_available_centers.
    pub available_count: usize,
}

/// Search for the newest issue that enough centers have. Every center whose
/// catalog entry lists issues takes part: the ultra-rapid centers `igs_ult`,
/// `cod_ult`, `esa_ult` and `gfz_ult`, and the near-real-time center `wum_nrt`
/// with its hourly issues.
///
/// Create with sidereon_common_issue_plan_new and release with
/// sidereon_common_issue_plan_free. sidereon_common_issue_plan_record needs
/// exclusive access to the handle.
pub struct SidereonCommonIssuePlan {
    inner: CommonIssuePlan,
}

// --- addresses ---------------------------------------------------------------

fn refusal_to_c(refusal: ProductRequestRefusal) -> SidereonProductRequestRefusal {
    use SidereonProductRequestRefusal as C;
    match refusal {
        ProductRequestRefusal::MalformedUrl => C::MalformedUrl,
        ProductRequestRefusal::UnsupportedScheme => C::UnsupportedScheme,
        ProductRequestRefusal::InsecureScheme => C::InsecureScheme,
        ProductRequestRefusal::UserInfo => C::UserInfo,
        ProductRequestRefusal::Port => C::Port,
        ProductRequestRefusal::Host => C::Host,
        ProductRequestRefusal::TooManyRedirects => C::TooManyRedirects,
        _ => C::Other,
    }
}

/// Text that arrived as bytes. A byte sequence that is not UTF-8 becomes a
/// non-ASCII character, which the address check refuses as malformed.
unsafe fn address_text<'a>(
    op: &str,
    name: &str,
    text: *const u8,
    len: usize,
) -> Result<std::borrow::Cow<'a, str>, SidereonStatus> {
    Ok(String::from_utf8_lossy(require_slice(text, len, op, name)?))
}

unsafe fn write_target(
    op: &str,
    out_target: *mut *mut SidereonProductRequestTarget,
    out_refusal: *mut SidereonProductRequestRefusal,
    decide: impl FnOnce() -> Result<Result<ProductRequestTarget, ProductRequestRefusal>, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        if !out_refusal.is_null() {
            out_refusal.write(SidereonProductRequestRefusal::None);
        }
        let out_target = c_try!(require_out(out_target, op, "out_target"));
        *out_target = ptr::null_mut();
        match c_try!(decide()) {
            Ok(inner) => {
                write_boxed_handle(out_target, SidereonProductRequestTarget { inner });
                SidereonStatus::Ok
            }
            Err(refusal) => {
                if !out_refusal.is_null() {
                    out_refusal.write(refusal_to_c(refusal));
                }
                record_engine_error(
                    SidereonEngineErrorFamily::ProductRequest,
                    op,
                    json!({
                        "kind": refusal.code(),
                        "message": refusal.to_string(),
                        "fields": {},
                    }),
                );
                extra_invalid_arg(op, refusal)
            }
        }
    })
}

/// Check the first address of a product request.
///
/// `source` is one of SidereonDistributionSource_*. The address goes only to
/// the hosts that the source allows, over `https`; `http` is refused. Send the
/// request to exactly the URL of the target. A refusal is
/// SIDEREON_STATUS_INVALID_ARGUMENT with its reason in `out_refusal`, which may
/// be NULL, and in SIDEREON_ENGINE_ERROR_FAMILY_PRODUCT_REQUEST. Neither the
/// error text nor the payload contains any part of the address. Delegates to
/// `sidereon_core::acquisition::product_request_target`.
///
/// Safety: `url` must point to `url_len` readable bytes, or may be NULL when
/// `url_len` is zero; `out_target` must point to writable storage;
/// `out_refusal` must point to writable storage or be NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_product_request_target(
    source: u32,
    url: *const u8,
    url_len: usize,
    out_target: *mut *mut SidereonProductRequestTarget,
    out_refusal: *mut SidereonProductRequestRefusal,
) -> SidereonStatus {
    const OP: &str = "sidereon_product_request_target";
    write_target(OP, out_target, out_refusal, || {
        let source = source_from_c(OP, "source", source)?;
        let url = address_text(OP, "url", url, url_len)?;
        Ok(core_acquisition::product_request_target(source, &url))
    })
}

/// Check the `Location` of a redirect and return the address to request next.
///
/// `current` is the address that answered with the redirect, as an earlier
/// target gave it. `location` is the header value, which may be relative; pass
/// length zero if there is none. `redirects_followed` is the number of
/// redirects followed before this one. For the NASA CDDIS source a redirect to
/// `http` on one of its two hosts becomes the same address over `https`; every
/// other `http` redirect is refused. Refusals are reported as by
/// sidereon_product_request_target. Delegates to
/// `sidereon_core::acquisition::resolve_product_redirect`.
///
/// Safety: `current` and `location` must point to their stated numbers of
/// readable bytes, or may be NULL when that number is zero; `out_target` must
/// point to writable storage; `out_refusal` must point to writable storage or
/// be NULL.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_resolve_product_redirect(
    source: u32,
    current: *const u8,
    current_len: usize,
    location: *const u8,
    location_len: usize,
    redirects_followed: u8,
    out_target: *mut *mut SidereonProductRequestTarget,
    out_refusal: *mut SidereonProductRequestRefusal,
) -> SidereonStatus {
    const OP: &str = "sidereon_resolve_product_redirect";
    write_target(OP, out_target, out_refusal, || {
        let source = source_from_c(OP, "source", source)?;
        let current = address_text(OP, "current", current, current_len)?;
        let location = address_text(OP, "location", location, location_len)?;
        Ok(core_acquisition::resolve_product_redirect(
            source,
            &current,
            &location,
            redirects_followed,
        ))
    })
}

/// Read the properties of a checked address.
///
/// Safety: `target` must be a live handle; `out` must point to writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_product_request_target_info(
    target: *const SidereonProductRequestTarget,
    out: *mut SidereonProductRequestTargetInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_product_request_target_info";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonProductRequestTargetInfo {
            credentials: SidereonProductCredentialScope::None as u32,
            upgraded_from_http: false,
            url_len: 0,
            host_len: 0,
        };
        let target = &c_try!(require_ref(target, OP, "target")).inner;
        let credentials = match target.credentials {
            ProductCredentialScope::None => SidereonProductCredentialScope::None,
            ProductCredentialScope::EarthdataArchive => {
                SidereonProductCredentialScope::EarthdataArchive
            }
            ProductCredentialScope::EarthdataLogin => {
                SidereonProductCredentialScope::EarthdataLogin
            }
            other => {
                return extra_invalid_arg(
                    OP,
                    format!("unsupported credential scope {}", other.code()),
                )
            }
        };
        *out = SidereonProductRequestTargetInfo {
            credentials: credentials as u32,
            upgraded_from_http: target.upgraded_from_http,
            url_len: target.url.len(),
            host_len: target.host.len(),
        };
        SidereonStatus::Ok
    })
}

unsafe fn copy_text(
    op: &str,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    text: impl FnOnce() -> Result<String, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(op, out_written, out_required));
        let text = c_try!(text());
        c_try!(copy_prefix_to_c(
            op,
            "out",
            text.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy the complete `https` URL of a checked address, without user
/// information and fragment.
///
/// Uses the standard variable-length byte-output contract; the text is not
/// null-terminated.
///
/// Safety: `target` must be a live handle; `out` must point to `out_len`
/// writable bytes, or be NULL when `out_len` is zero; both count pointers must
/// point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_product_request_target_url(
    target: *const SidereonProductRequestTarget,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_product_request_target_url";
    clear_outputs!([out_written, out_required; out => out_len], [target]);
    copy_text(OP, out, out_len, out_written, out_required, || {
        Ok(require_ref(target, OP, "target")?.inner.url.clone())
    })
}

/// Copy the lower-case host of a checked address.
///
/// Uses the standard variable-length byte-output contract; the text is not
/// null-terminated.
///
/// Safety: as for sidereon_product_request_target_url.
#[no_mangle]
pub unsafe extern "C" fn sidereon_product_request_target_host(
    target: *const SidereonProductRequestTarget,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_product_request_target_host";
    clear_outputs!([out_written, out_required; out => out_len], [target]);
    copy_text(OP, out, out_len, out_written, out_required, || {
        Ok(require_ref(target, OP, "target")?.inner.host.clone())
    })
}

/// Release a checked address. NULL is a no-op.
///
/// Safety: `target` must be NULL or a live handle that is not used again.
#[no_mangle]
pub unsafe extern "C" fn sidereon_product_request_target_free(
    target: *mut SidereonProductRequestTarget,
) {
    free_boxed(target);
}

// --- ordered sources -----------------------------------------------------------

fn source_outcome_from_c(
    op: &str,
    label: &str,
    value: u32,
) -> Result<ProductSourceOutcome, SidereonStatus> {
    use SidereonProductSourceOutcome as C;
    Ok(match value {
        v if v == C::NotPublished as u32 => ProductSourceOutcome::NotPublished,
        v if v == C::OfflineMiss as u32 => ProductSourceOutcome::OfflineMiss,
        v if v == C::Retired as u32 => ProductSourceOutcome::Retired,
        v if v == C::NotCarried as u32 => ProductSourceOutcome::NotCarried,
        v if v == C::Unavailable as u32 => ProductSourceOutcome::Unavailable,
        v if v == C::Rejected as u32 => ProductSourceOutcome::Rejected,
        v if v == C::LoginFailed as u32 => ProductSourceOutcome::LoginFailed,
        v if v == C::CacheFailed as u32 => ProductSourceOutcome::CacheFailed,
        other => return Err(invalid_discriminant(op, label, other)),
    })
}

/// Decide whether a catalog fetch asks its next source.
///
/// `outcome` is one of SidereonProductSourceOutcome_*. Only `Rejected`,
/// `LoginFailed` and `CacheFailed` stop the list. This is the rule for one exact
/// product; sidereon_candidate_walk_step has the one for a walk over several
/// candidates, in which `LoginFailed` and `Rejected` do not always end the walk.
/// A refused call leaves `Stop` in the output. Delegates to
/// `sidereon_core::acquisition::catalog_source_action`.
///
/// Safety: `out_action` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_catalog_source_action(
    outcome: u32,
    out_action: *mut SidereonProductSourceAction,
) -> SidereonStatus {
    const OP: &str = "sidereon_catalog_source_action";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_action, OP, "out_action"));
        *out = SidereonProductSourceAction::Stop;
        let outcome = c_try!(source_outcome_from_c(OP, "outcome", outcome));
        *out = match core_acquisition::catalog_source_action(outcome) {
            ProductSourceAction::Continue => SidereonProductSourceAction::Continue,
            // An action of a later engine version ends the list as well.
            _ => SidereonProductSourceAction::Stop,
        };
        SidereonStatus::Ok
    })
}

/// Summarize the attempts of a catalog fetch that ended without a product.
///
/// `outcomes` holds one SidereonProductSourceOutcome_* value per attempt, in
/// order. The first attempt that stops the list decides, else the first
/// unavailable one, else the first retired one. Without any of these the product is absent if a
/// source that carries it was asked, else the first attempt is the failure. An
/// empty list gives the kind `None`. Delegates to
/// `sidereon_core::acquisition::summarize_catalog_sources`.
///
/// Safety: `outcomes` must point to `outcome_count` readable values, or may be
/// NULL when the count is zero; `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_summarize_catalog_sources(
    outcomes: *const u32,
    outcome_count: usize,
    out: *mut SidereonProductSourceSummary,
) -> SidereonStatus {
    const OP: &str = "sidereon_summarize_catalog_sources";
    clear_outputs!([out], [outcomes => outcome_count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let outcomes = c_try!(require_slice(outcomes, outcome_count, OP, "outcomes"))
            .iter()
            .map(|&outcome| source_outcome_from_c(OP, "outcomes", outcome))
            .collect::<Result<Vec<_>, _>>();
        let outcomes = c_try!(outcomes);
        let out = c_try!(require_out(out, OP, "out"));
        let (kind, attempt) = match core_acquisition::summarize_catalog_sources(&outcomes) {
            None => (SidereonProductSourceSummaryKind::None, 0),
            Some(ProductSourceSummary::Absent) => (SidereonProductSourceSummaryKind::Absent, 0),
            Some(ProductSourceSummary::Failed { attempt }) => {
                (SidereonProductSourceSummaryKind::Failed, attempt)
            }
            Some(other) => {
                return extra_invalid_arg(OP, format!("unsupported source summary {other:?}"))
            }
        };
        *out = SidereonProductSourceSummary {
            kind: kind as u32,
            attempt,
        };
        SidereonStatus::Ok
    })
}

// --- failures ------------------------------------------------------------------

/// Write an optional value. Without one the output keeps its cleared value.
unsafe fn write_present<T: Copy>(
    op: &str,
    out: *mut T,
    out_name: &str,
    out_present: *mut bool,
    value: impl FnOnce() -> Result<Option<T>, SidereonStatus>,
) -> SidereonStatus {
    engine_error_operation_boundary(op, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, op, out_name));
        let out_present = c_try!(require_out(out_present, op, "out_present"));
        *out_present = false;
        if let Some(value) = c_try!(value()) {
            *out = value;
            *out_present = true;
        }
        SidereonStatus::Ok
    })
}

fn failure_kind_from_c(op: &str, value: u32) -> Result<AcquisitionFailureKind, SidereonStatus> {
    use SidereonAcquisitionFailureKind as C;
    Ok(match value {
        v if v == C::AuthenticationRequired as u32 => {
            AcquisitionFailureKind::AuthenticationRequired
        }
        v if v == C::AuthenticationFailed as u32 => AcquisitionFailureKind::AuthenticationFailed,
        v if v == C::AuthorizationDenied as u32 => AcquisitionFailureKind::AuthorizationDenied,
        v if v == C::ProductNotPublished as u32 => AcquisitionFailureKind::ProductNotPublished,
        v if v == C::RetiredEndpoint as u32 => AcquisitionFailureKind::RetiredEndpoint,
        v if v == C::RedirectPolicyFailure as u32 => AcquisitionFailureKind::RedirectPolicyFailure,
        v if v == C::MalformedUrl as u32 => AcquisitionFailureKind::MalformedUrl,
        v if v == C::Transport as u32 => AcquisitionFailureKind::Transport,
        v if v == C::HttpClient as u32 => AcquisitionFailureKind::HttpClient,
        v if v == C::HttpStatus as u32 => AcquisitionFailureKind::HttpStatus,
        v if v == C::InvalidContentType as u32 => AcquisitionFailureKind::InvalidContentType,
        v if v == C::ErrorDocument as u32 => AcquisitionFailureKind::ErrorDocument,
        v if v == C::ContentLengthMismatch as u32 => AcquisitionFailureKind::ContentLengthMismatch,
        v if v == C::DownloadSizeExceeded as u32 => AcquisitionFailureKind::DownloadSizeExceeded,
        v if v == C::ChecksumMismatch as u32 => AcquisitionFailureKind::ChecksumMismatch,
        v if v == C::Decompression as u32 => AcquisitionFailureKind::Decompression,
        v if v == C::ProductValidation as u32 => AcquisitionFailureKind::ProductValidation,
        v if v == C::CacheRead as u32 => AcquisitionFailureKind::CacheRead,
        v if v == C::CacheWrite as u32 => AcquisitionFailureKind::CacheWrite,
        v if v == C::OfflineCacheMiss as u32 => AcquisitionFailureKind::OfflineCacheMiss,
        v if v == C::UnsupportedDistribution as u32 => {
            AcquisitionFailureKind::UnsupportedDistribution
        }
        v if v == C::Unclassified as u32 => AcquisitionFailureKind::Unclassified,
        other => return Err(invalid_discriminant(op, "kind", other)),
    })
}

fn failure_kind_to_c(kind: AcquisitionFailureKind) -> SidereonAcquisitionFailureKind {
    use SidereonAcquisitionFailureKind as C;
    match kind {
        AcquisitionFailureKind::AuthenticationRequired => C::AuthenticationRequired,
        AcquisitionFailureKind::AuthenticationFailed => C::AuthenticationFailed,
        AcquisitionFailureKind::AuthorizationDenied => C::AuthorizationDenied,
        AcquisitionFailureKind::ProductNotPublished => C::ProductNotPublished,
        AcquisitionFailureKind::RetiredEndpoint => C::RetiredEndpoint,
        AcquisitionFailureKind::RedirectPolicyFailure => C::RedirectPolicyFailure,
        AcquisitionFailureKind::MalformedUrl => C::MalformedUrl,
        AcquisitionFailureKind::Transport => C::Transport,
        AcquisitionFailureKind::HttpClient => C::HttpClient,
        AcquisitionFailureKind::HttpStatus => C::HttpStatus,
        AcquisitionFailureKind::InvalidContentType => C::InvalidContentType,
        AcquisitionFailureKind::ErrorDocument => C::ErrorDocument,
        AcquisitionFailureKind::ContentLengthMismatch => C::ContentLengthMismatch,
        AcquisitionFailureKind::DownloadSizeExceeded => C::DownloadSizeExceeded,
        AcquisitionFailureKind::ChecksumMismatch => C::ChecksumMismatch,
        AcquisitionFailureKind::Decompression => C::Decompression,
        AcquisitionFailureKind::ProductValidation => C::ProductValidation,
        AcquisitionFailureKind::CacheRead => C::CacheRead,
        AcquisitionFailureKind::CacheWrite => C::CacheWrite,
        AcquisitionFailureKind::OfflineCacheMiss => C::OfflineCacheMiss,
        AcquisitionFailureKind::UnsupportedDistribution => C::UnsupportedDistribution,
        _ => C::Unclassified,
    }
}

fn transport_kind_from_c(
    op: &str,
    label: &str,
    value: u32,
    number: i64,
) -> Result<TransportFailureKind, SidereonStatus> {
    use SidereonTransportFailureKind as C;
    Ok(match value {
        v if v == C::Timeout as u32 => TransportFailureKind::Timeout,
        v if v == C::Connection as u32 => TransportFailureKind::Connection,
        v if v == C::FtpRefused as u32 => TransportFailureKind::FtpRefused,
        v if v == C::InvalidStatus as u32 => TransportFailureKind::InvalidStatus(number),
        v if v == C::Other as u32 => TransportFailureKind::Other,
        other => return Err(invalid_discriminant(op, label, other)),
    })
}

/// Copy the stable name of a failure, as fetch reports state it.
///
/// `kind` is one of SidereonAcquisitionFailureKind_*. Uses the standard
/// variable-length byte-output contract; the text is not null-terminated.
/// Delegates to `sidereon_core::acquisition::AcquisitionFailureKind::code`.
///
/// Safety: `out` must point to `out_len` writable bytes, or be NULL when
/// `out_len` is zero; both count pointers must point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_acquisition_failure_kind_code(
    kind: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_acquisition_failure_kind_code";
    clear_outputs!([out_written, out_required; out => out_len], []);
    copy_text(OP, out, out_len, out_written, out_required, || {
        Ok(failure_kind_from_c(OP, kind)?.code().to_string())
    })
}

/// Read a failure from its name. A text that is no name is not an error:
/// `out_present` is then false.
///
/// Safety: `code` must point to `code_len` readable bytes, or may be NULL when
/// `code_len` is zero; `out_kind` and `out_present` must point to writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_acquisition_failure_kind_from_code(
    code: *const u8,
    code_len: usize,
    out_kind: *mut SidereonAcquisitionFailureKind,
    out_present: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_acquisition_failure_kind_from_code";
    clear_outputs!([out_kind, out_present], [code => code_len]);
    write_present(OP, out_kind, "out_kind", out_present, || {
        let code = require_slice(code, code_len, OP, "code")?;
        Ok(std::str::from_utf8(code)
            .ok()
            .and_then(AcquisitionFailureKind::from_code)
            .map(failure_kind_to_c))
    })
}

/// The failure that a final HTTP status is. `out_present` is false for 200 to
/// 299.
///
/// `credentials_stated` says whether the caller stated credentials. A status from
/// 300 to 399 is final only if its redirect was refused. A number outside 100 to
/// 599 is no HTTP status; the failure is then `Transport` with
/// SIDEREON_TRANSPORT_FAILURE_KIND_INVALID_STATUS. Delegates to
/// `sidereon_core::acquisition::AcquisitionFailureKind::from_status`.
///
/// Safety: `out_kind` and `out_present` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_acquisition_failure_kind_from_status(
    status: u16,
    credentials_stated: bool,
    out_kind: *mut SidereonAcquisitionFailureKind,
    out_present: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_acquisition_failure_kind_from_status";
    clear_outputs!([out_kind, out_present], []);
    write_present(OP, out_kind, "out_kind", out_present, || {
        Ok(AcquisitionFailureKind::from_status(status, credentials_stated).map(failure_kind_to_c))
    })
}

/// Whether the cause of a failure is on the caller's own host: the cache cannot
/// be read, locked or written.
///
/// Such a failure ends the whole fetch, also with
/// SIDEREON_CENTER_FAILURE_POLICY_RECORD. It says nothing about a center.
///
/// Safety: `out_is_own_host` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_acquisition_failure_kind_is_own_host(
    kind: u32,
    out_is_own_host: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_acquisition_failure_kind_is_own_host";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_is_own_host, OP, "out_is_own_host"));
        *out = false;
        *out = c_try!(failure_kind_from_c(OP, kind)).is_own_host();
        SidereonStatus::Ok
    })
}

/// How an attempt that failed counts for the next source and the next candidate.
///
/// `kind` is one of SidereonAcquisitionFailureKind_* and `source`, the source that
/// was asked, one of SidereonDistributionSource_*. `status` is the HTTP status of
/// the last answer, or zero. `transport` is one of SidereonTransportFailureKind_*
/// and read for `Transport` only. `url` is the address that gave the last answer,
/// or empty.
///
/// The outcome is `LoginFailed` for every failure of the login of the NASA CDDIS
/// source, the only one that takes credentials: HTTP status 401 or 403, missing
/// or unreadable credentials, and a web page from the login host in the place of
/// the product. The status 401 or 403 of any other source is `Rejected`.
/// `CacheRead` and `CacheWrite` are `CacheFailed`. A refused call leaves
/// `Rejected` in the output. Delegates to
/// `sidereon_core::acquisition::AcquisitionFailure::outcome`.
///
/// Safety: `url` must point to `url_len` readable bytes, or may be NULL when
/// `url_len` is zero; `out_outcome` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_acquisition_failure_outcome(
    kind: u32,
    source: u32,
    status: u16,
    transport: u32,
    url: *const u8,
    url_len: usize,
    out_outcome: *mut SidereonProductSourceOutcome,
) -> SidereonStatus {
    const OP: &str = "sidereon_acquisition_failure_outcome";
    clear_outputs!([out_outcome], [url => url_len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        use SidereonProductSourceOutcome as C;
        let out = c_try!(require_out(out_outcome, OP, "out_outcome"));
        *out = C::Rejected;
        let kind = c_try!(failure_kind_from_c(OP, kind));
        let source = c_try!(source_from_c(OP, "source", source));
        let url = c_try!(address_text(OP, "url", url, url_len));
        let transport = match kind {
            AcquisitionFailureKind::Transport => {
                Some(c_try!(transport_kind_from_c(OP, "transport", transport, 0)))
            }
            _ => None,
        };
        let failure = AcquisitionFailure::new(kind, source)
            .with_status((status != 0).then_some(status))
            .with_transport(transport)
            .with_url((!url.is_empty()).then_some(&*url));
        *out = match failure.outcome() {
            ProductSourceOutcome::NotPublished => C::NotPublished,
            ProductSourceOutcome::OfflineMiss => C::OfflineMiss,
            ProductSourceOutcome::Retired => C::Retired,
            ProductSourceOutcome::NotCarried => C::NotCarried,
            ProductSourceOutcome::Unavailable => C::Unavailable,
            ProductSourceOutcome::LoginFailed => C::LoginFailed,
            ProductSourceOutcome::Rejected => C::Rejected,
            ProductSourceOutcome::CacheFailed => C::CacheFailed,
            other => return extra_invalid_arg(OP, format!("unsupported outcome {other:?}")),
        };
        SidereonStatus::Ok
    })
}

/// Copy the stable name of a transport failure: `timeout`, `connection`,
/// `ftp_perm`, `http_<number>` or `other`.
///
/// `kind` is one of SidereonTransportFailureKind_*. `number` is read for
/// `InvalidStatus` only. Uses the standard variable-length byte-output contract;
/// the text is not null-terminated.
///
/// Safety: as for sidereon_acquisition_failure_kind_code.
#[no_mangle]
pub unsafe extern "C" fn sidereon_transport_failure_kind_code(
    kind: u32,
    number: i64,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_transport_failure_kind_code";
    clear_outputs!([out_written, out_required; out => out_len], []);
    copy_text(OP, out, out_len, out_written, out_required, || {
        Ok(transport_kind_from_c(OP, "kind", kind, number)?.code())
    })
}

/// Read a transport failure from its name. `out_number` is the number of
/// `http_<number>`, else zero; an HTTP status from 100 to 599 is none. A text that
/// is no name is not an error: `out_present` is then false.
///
/// Safety: `code` must point to `code_len` readable bytes, or may be NULL when
/// `code_len` is zero; the outputs must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_transport_failure_kind_from_code(
    code: *const u8,
    code_len: usize,
    out_kind: *mut SidereonTransportFailureKind,
    out_number: *mut i64,
    out_present: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_transport_failure_kind_from_code";
    clear_outputs!([out_kind, out_number, out_present], [code => code_len]);
    write_present(OP, out_kind, "out_kind", out_present, || {
        use SidereonTransportFailureKind as C;
        let out_number = require_out(out_number, OP, "out_number")?;
        let code = require_slice(code, code_len, OP, "code")?;
        let kind = std::str::from_utf8(code)
            .ok()
            .and_then(TransportFailureKind::from_code);
        Ok(kind.map(|kind| match kind {
            TransportFailureKind::Timeout => C::Timeout,
            TransportFailureKind::Connection => C::Connection,
            TransportFailureKind::FtpRefused => C::FtpRefused,
            TransportFailureKind::InvalidStatus(number) => {
                *out_number = number;
                C::InvalidStatus
            }
            _ => C::Other,
        }))
    })
}

/// The next step of a walk over candidates, such as the issues of an ultra-rapid
/// center from the newest to the oldest.
///
/// The caller repeats two actions: get the step, and for `Ask` ask that source and
/// add the outcome to `attempts`. A walk ends with the first product: the caller
/// has it, stops by itself and does not call this function again, because no step
/// says that the product is there. Without a product it ends with another step.
///
/// The rule:
///
/// - The sources are asked for a candidate in their order. If an archive answers
///   that it does not have the candidate and no source gives it, the walk goes on
///   to the next candidate, also if another source failed. An older product is
///   then returned, and the failure stands in the attempts of the report.
/// - A source that failed with its login or was unavailable (timeout, no
///   connection, HTTP status 408, 429 or 5xx) is not asked again in the walk of
///   this center. The walk of another center asks it again. No entry says so for
///   the later candidates. For them the source counts as failed.
/// - If no archive answers that it does not have the candidate, the walk ends.
///   This includes the failure of an only source and a candidate that no source
///   carries. Without network access the walk goes on if the cache lacks the
///   candidate and no source failed.
/// - A rejected attempt is a wrong checksum or content, a refused redirect, a final
///   refusal of an FTP server, or any other HTTP status except 410. No further
///   source is asked for that candidate. If an earlier source answered that it does
///   not have the candidate, the walk goes on to the next one and asks this source
///   again there. Without network access it also does if the cache lacks the
///   candidate for an earlier source and none before failed. Otherwise the walk ends
///   at once, with this failure as its result.
/// - A cache that cannot be read or written always ends the walk at once and is its
///   result.
/// - Otherwise, if no candidate gives a product, the result is the first failure.
///   The product is absent only if no source failed.
///
/// A fetch of one exact product does not walk, see sidereon_catalog_source_action.
///
/// Only the search for a common issue calls this function again after a product.
/// There a SidereonCommonIssuePlan names one issue after the other, and
/// `candidate_count` grows with each. The attempts of the earlier issues of the
/// center stay in the list, and an issue that a source gave ends with an attempt
/// whose `delivered` is true. With such an attempt `Exhausted` says nothing about
/// a missing product, only that the plan has to name the next issue.
///
/// An empty list of sources, an attempt that the walk did not ask for and an
/// unknown outcome are refused with SIDEREON_STATUS_INVALID_ARGUMENT. Delegates to
/// `sidereon_core::acquisition::candidate_walk_step`.
///
/// Safety: `attempts` must point to `attempt_count` readable values, or may be
/// NULL when the count is zero; `out_step` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_candidate_walk_step(
    candidate_count: usize,
    source_count: usize,
    attempts: *const SidereonCandidateAttempt,
    attempt_count: usize,
    out_step: *mut SidereonCandidateWalkStep,
) -> SidereonStatus {
    const OP: &str = "sidereon_candidate_walk_step";
    clear_outputs!([out_step], [attempts => attempt_count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        use SidereonCandidateWalkStepKind as Kind;
        let attempts = c_try!(require_slice(attempts, attempt_count, OP, "attempts"))
            .iter()
            .map(|attempt| {
                Ok(if attempt.delivered {
                    CandidateAttempt::delivered(attempt.candidate, attempt.source)
                } else {
                    CandidateAttempt::failed(
                        attempt.candidate,
                        attempt.source,
                        source_outcome_from_c(OP, "attempts", attempt.outcome)?,
                    )
                })
            })
            .collect::<Result<Vec<_>, _>>();
        let attempts = c_try!(attempts);
        let out = c_try!(require_out(out_step, OP, "out_step"));
        let step =
            |kind: Kind, candidate, source, attempt: Option<usize>| SidereonCandidateWalkStep {
                kind: kind as u32,
                candidate,
                source,
                has_attempt: attempt.is_some(),
                attempt: attempt.unwrap_or_default(),
            };
        *out = match core_acquisition::candidate_walk_step(candidate_count, source_count, &attempts)
        {
            Ok(CandidateWalkStep::Ask { candidate, source }) => {
                step(Kind::Ask, candidate, source, None)
            }
            Ok(CandidateWalkStep::Stopped { attempt }) => step(Kind::Stopped, 0, 0, Some(attempt)),
            Ok(CandidateWalkStep::Exhausted { failure }) => step(Kind::Exhausted, 0, 0, failure),
            Ok(other) => return extra_invalid_arg(OP, format!("unsupported step {other:?}")),
            Err(error) => return extra_invalid_arg(OP, error),
        };
        SidereonStatus::Ok
    })
}

// --- centers -------------------------------------------------------------------

/// The policy a fetch over several centers uses when the caller states none.
///
/// Safety: `out_policy` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_center_failure_policy_default(
    out_policy: *mut SidereonCenterFailurePolicy,
) -> SidereonStatus {
    const OP: &str = "sidereon_center_failure_policy_default";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_policy, OP, "out_policy"));
        *out = match CenterFailurePolicy::default() {
            CenterFailurePolicy::Record => SidereonCenterFailurePolicy::Record,
            _ => SidereonCenterFailurePolicy::Stop,
        };
        SidereonStatus::Ok
    })
}

fn absence_reason_from_c(op: &str, value: u32) -> Result<CenterAbsenceReason, SidereonStatus> {
    use SidereonCenterAbsenceReason as C;
    Ok(match value {
        v if v == C::NoCandidate as u32 => CenterAbsenceReason::NoCandidate,
        v if v == C::CatalogUnavailable as u32 => CenterAbsenceReason::CatalogUnavailable,
        v if v == C::OfflineCacheMiss as u32 => CenterAbsenceReason::OfflineCacheMiss,
        v if v == C::ProductNotPublished as u32 => CenterAbsenceReason::ProductNotPublished,
        v if v == C::ChecksumMismatch as u32 => CenterAbsenceReason::ChecksumMismatch,
        v if v == C::HttpStatus as u32 => CenterAbsenceReason::HttpStatus,
        v if v == C::Unclassified as u32 => CenterAbsenceReason::Unclassified,
        v if v == C::AuthenticationRequired as u32 => CenterAbsenceReason::AuthenticationRequired,
        v if v == C::AuthenticationFailed as u32 => CenterAbsenceReason::AuthenticationFailed,
        v if v == C::AuthorizationDenied as u32 => CenterAbsenceReason::AuthorizationDenied,
        v if v == C::RetiredEndpoint as u32 => CenterAbsenceReason::RetiredEndpoint,
        v if v == C::RedirectPolicyFailure as u32 => CenterAbsenceReason::RedirectPolicyFailure,
        v if v == C::MalformedUrl as u32 => CenterAbsenceReason::MalformedUrl,
        v if v == C::Transport as u32 => CenterAbsenceReason::Transport,
        v if v == C::HttpClient as u32 => CenterAbsenceReason::HttpClient,
        v if v == C::InvalidContentType as u32 => CenterAbsenceReason::InvalidContentType,
        v if v == C::ErrorDocument as u32 => CenterAbsenceReason::ErrorDocument,
        v if v == C::ContentLengthMismatch as u32 => CenterAbsenceReason::ContentLengthMismatch,
        v if v == C::DownloadSizeExceeded as u32 => CenterAbsenceReason::DownloadSizeExceeded,
        v if v == C::Decompression as u32 => CenterAbsenceReason::Decompression,
        v if v == C::ProductValidation as u32 => CenterAbsenceReason::ProductValidation,
        v if v == C::UnsupportedDistribution as u32 => CenterAbsenceReason::UnsupportedDistribution,
        other => return Err(invalid_discriminant(op, "reason", other)),
    })
}

fn absence_reason_to_c(reason: CenterAbsenceReason) -> SidereonCenterAbsenceReason {
    use SidereonCenterAbsenceReason as C;
    match reason {
        CenterAbsenceReason::NoCandidate => C::NoCandidate,
        CenterAbsenceReason::CatalogUnavailable => C::CatalogUnavailable,
        CenterAbsenceReason::OfflineCacheMiss => C::OfflineCacheMiss,
        CenterAbsenceReason::ProductNotPublished => C::ProductNotPublished,
        CenterAbsenceReason::ChecksumMismatch => C::ChecksumMismatch,
        CenterAbsenceReason::HttpStatus => C::HttpStatus,
        CenterAbsenceReason::AuthenticationRequired => C::AuthenticationRequired,
        CenterAbsenceReason::AuthenticationFailed => C::AuthenticationFailed,
        CenterAbsenceReason::AuthorizationDenied => C::AuthorizationDenied,
        CenterAbsenceReason::RetiredEndpoint => C::RetiredEndpoint,
        CenterAbsenceReason::RedirectPolicyFailure => C::RedirectPolicyFailure,
        CenterAbsenceReason::MalformedUrl => C::MalformedUrl,
        CenterAbsenceReason::Transport => C::Transport,
        CenterAbsenceReason::HttpClient => C::HttpClient,
        CenterAbsenceReason::InvalidContentType => C::InvalidContentType,
        CenterAbsenceReason::ErrorDocument => C::ErrorDocument,
        CenterAbsenceReason::ContentLengthMismatch => C::ContentLengthMismatch,
        CenterAbsenceReason::DownloadSizeExceeded => C::DownloadSizeExceeded,
        CenterAbsenceReason::Decompression => C::Decompression,
        CenterAbsenceReason::ProductValidation => C::ProductValidation,
        CenterAbsenceReason::UnsupportedDistribution => C::UnsupportedDistribution,
        _ => C::Unclassified,
    }
}

/// Copy the stable code of a reason, as fetch reports state it. A reason that is
/// also a SidereonAcquisitionFailureKind has the code of that kind.
///
/// `reason` is one of SidereonCenterAbsenceReason_*. Uses the standard
/// variable-length byte-output contract; the text is not null-terminated.
///
/// Safety: `out` must point to `out_len` writable bytes, or be NULL when
/// `out_len` is zero; both count pointers must point to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_center_absence_reason_code(
    reason: u32,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_center_absence_reason_code";
    clear_outputs!([out_written, out_required; out => out_len], []);
    copy_text(OP, out, out_len, out_written, out_required, || {
        Ok(absence_reason_from_c(OP, reason)?.code().to_string())
    })
}

/// Whether a center with this reason failed, as opposed to not having the
/// product. SidereonCenterFailurePolicy concerns failures only.
///
/// Safety: `out_is_failure` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_center_absence_reason_is_failure(
    reason: u32,
    out_is_failure: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_center_absence_reason_is_failure";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_is_failure, OP, "out_is_failure"));
        *out = false;
        *out = c_try!(absence_reason_from_c(OP, reason)).is_failure();
        SidereonStatus::Ok
    })
}

/// Read a reason from its code. `unclassified`, the code of `Unclassified` up to
/// version 4.9.0, is read too. A text that is no code is not an error:
/// `out_present` is then false.
///
/// Safety: `code` must point to `code_len` readable bytes, or may be NULL when
/// `code_len` is zero; `out_reason` and `out_present` must point to writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_center_absence_reason_from_code(
    code: *const u8,
    code_len: usize,
    out_reason: *mut SidereonCenterAbsenceReason,
    out_present: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_center_absence_reason_from_code";
    clear_outputs!([out_reason, out_present], [code => code_len]);
    write_present(OP, out_reason, "out_reason", out_present, || {
        let code = require_slice(code, code_len, OP, "code")?;
        Ok(std::str::from_utf8(code)
            .ok()
            .and_then(CenterAbsenceReason::from_code)
            .map(absence_reason_to_c))
    })
}

/// The reason for a center whose product could not be fetched.
///
/// `kind` is one of SidereonAcquisitionFailureKind_*. `out_present` is false for a
/// failure of the caller's own host
/// (sidereon_acquisition_failure_kind_is_own_host), which is never recorded as the
/// absence of a center.
///
/// Safety: `out_reason` and `out_present` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_center_absence_reason_from_failure(
    kind: u32,
    out_reason: *mut SidereonCenterAbsenceReason,
    out_present: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_center_absence_reason_from_failure";
    clear_outputs!([out_reason, out_present], []);
    write_present(OP, out_reason, "out_reason", out_present, || {
        Ok(
            CenterAbsenceReason::from_failure(failure_kind_from_c(OP, kind)?)
                .map(absence_reason_to_c),
        )
    })
}

// --- common issue ----------------------------------------------------------------

fn common_issue_error(op: &str, error: CommonIssueError) -> SidereonStatus {
    let (kind, fields) = match &error {
        CommonIssueError::NoIssueCenters => ("no_issue_centers", json!({})),
        CommonIssueError::InvalidRequirement => ("invalid_requirement", json!({})),
        CommonIssueError::UnexpectedOutcome => ("unexpected_outcome", json!({})),
        CommonIssueError::Catalog(source) => (
            "catalog",
            json!({"source": data_catalog_error_value(source)}),
        ),
        _ => ("unknown", json!({})),
    };
    record_engine_error(
        SidereonEngineErrorFamily::CommonIssue,
        op,
        json!({"kind": kind, "message": error.to_string(), "fields": fields}),
    );
    extra_invalid_arg(op, error)
}

fn empty_issue() -> SidereonUltraIssue {
    SidereonUltraIssue {
        year: 0,
        month: 0,
        day: 0,
        issue: [0; PRODUCT_TOKEN_C_BYTES],
    }
}

fn issue_to_c(op: &str, issue: &UltraIssue) -> Result<SidereonUltraIssue, SidereonStatus> {
    Ok(SidereonUltraIssue {
        year: issue.date.year,
        month: issue.date.month,
        day: issue.date.day,
        issue: fixed_text(op, "issue", &issue.issue)?,
    })
}

fn center_to_c(
    op: &str,
    center: AnalysisCenter,
) -> Result<SidereonAnalysisCenterCode, SidereonStatus> {
    Ok(SidereonAnalysisCenterCode {
        code: fixed_text(op, "center", center.code())?,
    })
}

/// Plan the search for the newest issue that several centers have, for a UTC
/// target time.
///
/// `requirement` is one of SidereonCommonIssueRequirement_*; `at_least` is read
/// for `AtLeast` only and counts centers with issues. Candidates are the
/// cataloged issues of the target day and the day before, newest first. Centers
/// without separate issues are not part of the plan. `cod_ult` catalogs only
/// issue `0000`, so with it in the list `All` can only select a `0000` issue.
/// Failures are in SIDEREON_ENGINE_ERROR_FAMILY_COMMON_ISSUE. Delegates to
/// `sidereon_core::acquisition::CommonIssuePlan::new`.
///
/// Safety: `centers` must point to `center_count` null-terminated UTF-8 center
/// codes; `out_plan` must point to writable storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_common_issue_plan_new(
    centers: *const *const c_char,
    center_count: usize,
    year: i32,
    month: u8,
    day: u8,
    hour: u8,
    minute: u8,
    second: u8,
    requirement: u32,
    at_least: usize,
    out_plan: *mut *mut SidereonCommonIssuePlan,
) -> SidereonStatus {
    const OP: &str = "sidereon_common_issue_plan_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_plan, OP, "out_plan"));
        *out = ptr::null_mut();
        let names = c_try!(require_slice(centers, center_count, OP, "centers"));
        let mut centers = Vec::with_capacity(names.len());
        for &name in names {
            centers.push(c_try!(center_from_c(OP, "centers", name)));
        }
        let target = ProductDate::new(year, month, day)
            .and_then(|date| ProductDateTime::new(date, hour, minute, second));
        let target = match target {
            Ok(target) => target,
            Err(error) => return map_catalog_error(OP, error),
        };
        let requirement = match requirement {
            v if v == SidereonCommonIssueRequirement::All as u32 => CommonIssueRequirement::All,
            v if v == SidereonCommonIssueRequirement::AtLeast as u32 => {
                CommonIssueRequirement::AtLeast(at_least)
            }
            other => return invalid_discriminant(OP, "requirement", other),
        };
        match CommonIssuePlan::new(&centers, target, requirement) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonCommonIssuePlan { inner });
                SidereonStatus::Ok
            }
            Err(error) => common_issue_error(OP, error),
        }
    })
}

/// Read the next step for the outcomes recorded so far. The call changes
/// nothing. Delegates to `CommonIssuePlan::step`.
///
/// Safety: `plan` must be a live handle; `out_step` must point to writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_common_issue_plan_step(
    plan: *const SidereonCommonIssuePlan,
    out_step: *mut SidereonCommonIssueStep,
) -> SidereonStatus {
    const OP: &str = "sidereon_common_issue_plan_step";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_step, OP, "out_step"));
        let exhausted = SidereonCommonIssueStep {
            kind: SidereonCommonIssueStepKind::Exhausted as u32,
            center: SidereonAnalysisCenterCode {
                code: [0; ANALYSIS_CENTER_C_BYTES],
            },
            issue: empty_issue(),
            available_count: 0,
        };
        *out = exhausted;
        let plan = c_try!(require_ref(plan, OP, "plan"));
        *out = match plan.inner.step() {
            CommonIssueStep::Probe { center, issue } => SidereonCommonIssueStep {
                kind: SidereonCommonIssueStepKind::Probe as u32,
                center: c_try!(center_to_c(OP, center)),
                issue: c_try!(issue_to_c(OP, &issue)),
                available_count: 0,
            },
            CommonIssueStep::Selected { issue, available } => SidereonCommonIssueStep {
                kind: SidereonCommonIssueStepKind::Selected as u32,
                issue: c_try!(issue_to_c(OP, &issue)),
                available_count: available.len(),
                ..exhausted
            },
            CommonIssueStep::Exhausted => exhausted,
            other => return extra_invalid_arg(OP, format!("unsupported step {other:?}")),
        };
        SidereonStatus::Ok
    })
}

/// Copy the centers that have the selected issue, in the order given to the
/// plan. The count is zero as long as the step is not `Selected`.
///
/// Uses the standard variable-length output contract.
///
/// Safety: `plan` must be a live handle; `out` must point to `out_len` writable
/// elements, or be NULL when `out_len` is zero; both count pointers must point
/// to writable size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_common_issue_plan_available_centers(
    plan: *const SidereonCommonIssuePlan,
    out: *mut SidereonAnalysisCenterCode,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_common_issue_plan_available_centers";
    clear_outputs!([out_written, out_required; out => out_len], [plan]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let plan = c_try!(require_ref(plan, OP, "plan"));
        let available = match plan.inner.step() {
            CommonIssueStep::Selected { available, .. } => available,
            _ => Vec::new(),
        };
        let centers = available
            .into_iter()
            .map(|center| center_to_c(OP, center))
            .collect::<Result<Vec<_>, _>>();
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            &c_try!(centers),
            out,
            out_len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Record the outcome of the current `Probe` step.
///
/// `center` and `issue` are those of the step and `outcome` is one of
/// SidereonCenterIssueOutcome_*. Any other center or issue, and any outcome
/// after the search has ended, is refused with the kind `unexpected_outcome`
/// and changes nothing. Delegates to `CommonIssuePlan::record`.
///
/// Safety: `plan` must be a live handle that no other call uses at the same
/// time; `center` must point to a null-terminated UTF-8 string; `issue` must
/// point to a SidereonUltraIssue.
#[no_mangle]
pub unsafe extern "C" fn sidereon_common_issue_plan_record(
    plan: *mut SidereonCommonIssuePlan,
    center: *const c_char,
    issue: *const SidereonUltraIssue,
    outcome: u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_common_issue_plan_record";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let plan = c_try!(require_mut(plan, OP, "plan"));
        let center = c_try!(center_from_c(OP, "center", center));
        let issue = c_try!(require_ref(issue, OP, "issue"));
        let date = match ProductDate::new(issue.year, issue.month, issue.day) {
            Ok(date) => date,
            Err(error) => return map_catalog_error(OP, error),
        };
        let issue = UltraIssue {
            date,
            issue: c_try!(fixed_text_from_c(OP, "issue.issue", &issue.issue)),
        };
        let outcome = match outcome {
            v if v == SidereonCenterIssueOutcome::Available as u32 => CenterIssueOutcome::Available,
            v if v == SidereonCenterIssueOutcome::Absent as u32 => CenterIssueOutcome::Absent,
            v if v == SidereonCenterIssueOutcome::Failed as u32 => CenterIssueOutcome::Failed,
            other => return invalid_discriminant(OP, "outcome", other),
        };
        match plan.inner.record(center, &issue, outcome) {
            Ok(()) => SidereonStatus::Ok,
            Err(error) => common_issue_error(OP, error),
        }
    })
}

/// Release a common-issue plan. NULL is a no-op.
///
/// Safety: `plan` must be NULL or a live handle that is not used again.
#[no_mangle]
pub unsafe extern "C" fn sidereon_common_issue_plan_free(plan: *mut SidereonCommonIssuePlan) {
    free_boxed(plan);
}
