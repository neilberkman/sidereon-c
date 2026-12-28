use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};

fn error_node(kind: &str, fields: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "kind": kind,
        "fields": fields,
    })
}

fn sgp4_input_kind_name(kind: sidereon_core::astro::sgp4::Sgp4InputErrorKind) -> &'static str {
    use sidereon_core::astro::sgp4::Sgp4InputErrorKind as K;
    match kind {
        K::NonFinite => "non_finite",
        K::NotPositive => "not_positive",
        K::Negative => "negative",
        K::OutOfRange => "out_of_range",
        K::Missing => "missing",
        K::FloatParse => "float_parse",
        K::IntParse => "int_parse",
        K::InvalidCivilDate => "invalid_civil_date",
        K::InvalidCivilTime => "invalid_civil_time",
    }
}

pub(crate) fn sgp4_error_value(error: &sidereon_core::astro::sgp4::Error) -> serde_json::Value {
    use sidereon_core::astro::sgp4::Error as E;
    match error {
        E::InvalidInput { field, kind } => error_node(
            "invalid_input",
            serde_json::json!({
                "field": field,
                "kind": sgp4_input_kind_name(*kind),
            }),
        ),
        E::NonFiniteOutput { field } => error_node(
            "non_finite_output",
            serde_json::json!({
                "field": field,
            }),
        ),
        E::InvalidTle(message) => error_node(
            "invalid_tle",
            serde_json::json!({
                "message": message,
            }),
        ),
        E::Sgp4 { code } => error_node(
            "sgp4",
            serde_json::json!({
                "code": code,
            }),
        ),
        E::ResonanceStepBudget { budget } => error_node(
            "resonance_step_budget",
            serde_json::json!({
                "budget": budget,
            }),
        ),
    }
}

pub(crate) fn look_angle_error_value(
    error: &sidereon_core::astro::passes::LookAngleError,
) -> serde_json::Value {
    use sidereon_core::astro::passes::LookAngleError as E;
    match error {
        E::InvalidInput { field, reason } => error_node(
            "invalid_input",
            serde_json::json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::Init(inner) => error_node(
            "init",
            serde_json::json!({
                "cause": sgp4_error_value(inner),
            }),
        ),
        E::Propagate(inner) => error_node(
            "propagate",
            serde_json::json!({
                "cause": sgp4_error_value(inner),
            }),
        ),
        E::FrameTransform(inner) => error_node(
            "frame_transform",
            serde_json::json!({
                "cause": crate::orbit_fit::frame_transform_error_value(inner),
            }),
        ),
    }
}

pub const TLE_FIELD_C_BYTES: usize = 32;

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSgp4ErrorKind {
    None = 0,
    InvalidInput = 1,
    NonFiniteOutput = 2,
    InvalidTle = 3,
    Engine = 4,
    ResonanceStepBudget = 5,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonSgp4ErrorInfo {
    pub kind: SidereonSgp4ErrorKind,
    pub has_code: bool,
    pub code: i32,
    pub has_budget: bool,
    pub budget: u64,
}

thread_local! {
    static LAST_SGP4_ERROR: std::cell::Cell<SidereonSgp4ErrorInfo> = const { std::cell::Cell::new(SidereonSgp4ErrorInfo { kind: SidereonSgp4ErrorKind::None, has_code: false, code: 0, has_budget: false, budget: 0 }) };
}

fn record_sgp4_error(error: &Sgp4Error) {
    let mut detail = SidereonSgp4ErrorInfo {
        kind: SidereonSgp4ErrorKind::None,
        has_code: false,
        code: 0,
        has_budget: false,
        budget: 0,
    };
    match error {
        Sgp4Error::InvalidInput { .. } => detail.kind = SidereonSgp4ErrorKind::InvalidInput,
        Sgp4Error::NonFiniteOutput { .. } => detail.kind = SidereonSgp4ErrorKind::NonFiniteOutput,
        Sgp4Error::InvalidTle(_) => detail.kind = SidereonSgp4ErrorKind::InvalidTle,
        Sgp4Error::Sgp4 { code } => {
            detail.kind = SidereonSgp4ErrorKind::Engine;
            detail.has_code = true;
            detail.code = *code;
        }
        Sgp4Error::ResonanceStepBudget { budget } => {
            detail.kind = SidereonSgp4ErrorKind::ResonanceStepBudget;
            detail.has_budget = true;
            detail.budget = *budget;
        }
    }
    LAST_SGP4_ERROR.with(|slot| slot.set(detail));
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_last_error_info(
    out_info: *mut SidereonSgp4ErrorInfo,
) -> SidereonStatus {
    clear_outputs!([out_info], []);
    ffi_boundary(
        "sidereon_sgp4_last_error_info",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_info,
                "sidereon_sgp4_last_error_info",
                "out_info"
            ));
            *out = LAST_SGP4_ERROR.with(std::cell::Cell::get);
            SidereonStatus::Ok
        },
    )
}

/// A parsed TLE and initialized SGP4 satellite. Opaque to C. Create with
/// sidereon_tle_load and release with sidereon_tle_free.
/// sidereon_tle_from_sgp4_satellite makes one without lines.
#[derive(Clone)]
pub struct SidereonTle {
    /// The elements of the lines; `None` for a satellite that did not come from lines.
    pub(crate) elements: Option<TleElements>,
    /// The name of the satellite in a constellation.
    pub(crate) id: String,
    pub(crate) satellite: Satellite,
    pub(crate) checksum_warnings: Vec<ChecksumWarning>,
}

impl SidereonTle {
    /// The elements of the lines, or the refusal of a satellite without them.
    pub(crate) fn line_elements(&self, fn_name: &str) -> Result<&TleElements, SidereonStatus> {
        self.elements
            .as_ref()
            .ok_or_else(|| extra_invalid_arg(fn_name, "the satellite did not come from TLE lines"))
    }
}

/// A propagation-ready SGP4 satellite from an OMM, a TLE handle or own elements.
pub struct SidereonSgp4Satellite {
    pub(crate) inner: Satellite,
}

/// Read the initialized element epoch without collapsing its split fraction.
///
/// Safety: satellite is a live handle; both outputs point to writable f64 storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_epoch_jd(
    satellite: *const SidereonSgp4Satellite,
    out_whole: *mut f64,
    out_fraction: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_whole, out_fraction], [satellite]);
    ffi_boundary(
        "sidereon_sgp4_satellite_epoch_jd",
        SidereonStatus::Panic,
        || {
            let whole = c_try!(require_out(
                out_whole,
                "sidereon_sgp4_satellite_epoch_jd",
                "out_whole"
            ));
            let fraction = c_try!(require_out(
                out_fraction,
                "sidereon_sgp4_satellite_epoch_jd",
                "out_fraction"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_sgp4_satellite_epoch_jd",
                whole,
                "out_whole",
                satellite,
                "satellite"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_sgp4_satellite_epoch_jd",
                fraction,
                "out_fraction",
                satellite,
                "satellite"
            ));
            let whole_range =
                checked_output_range("sidereon_sgp4_satellite_epoch_jd", whole, 1, "out_whole");
            let fraction_range = checked_output_range(
                "sidereon_sgp4_satellite_epoch_jd",
                fraction,
                1,
                "out_fraction",
            );
            c_try!(reject_overlapping_outputs(
                "sidereon_sgp4_satellite_epoch_jd",
                c_try!(whole_range),
                c_try!(fraction_range),
                "out_whole",
                "out_fraction"
            ));
            *whole = 0.0;
            *fraction = 0.0;
            let satellite = c_try!(require_ref(
                satellite,
                "sidereon_sgp4_satellite_epoch_jd",
                "satellite"
            ));
            let epoch = satellite.inner.epoch_jd();
            *whole = epoch.0;
            *fraction = epoch.1;
            SidereonStatus::Ok
        },
    )
}

/// Initialize an owned SGP4 satellite from an OMM's full core bridge.
///
/// Safety: omm must be a live OMM handle; out_satellite points to writable handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_from_omm(
    omm: *const crate::omm::SidereonOmm,
    out_satellite: *mut *mut SidereonSgp4Satellite,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sgp4_satellite_from_omm",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_satellite,
                "sidereon_sgp4_satellite_from_omm",
                "out_satellite"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_sgp4_satellite_from_omm",
                out,
                "out_satellite",
                omm,
                "omm"
            ));
            *out = ptr::null_mut();
            let omm = c_try!(require_ref(omm, "sidereon_sgp4_satellite_from_omm", "omm"));
            match Satellite::from_omm(&omm.inner) {
                Ok(inner) => {
                    write_boxed_handle(out, SidereonSgp4Satellite { inner });
                    SidereonStatus::Ok
                }
                Err(error) => map_sgp4_error("sidereon_sgp4_satellite_from_omm", error),
            }
        },
    )
}

/// Read the initialized OMM satellite epoch as seconds from J2000.
///
/// Safety: satellite is a live handle; out_epoch_j2000_s points to writable f64 storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_epoch_j2000_s(
    satellite: *const SidereonSgp4Satellite,
    out_epoch_j2000_s: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sgp4_satellite_epoch_j2000_s",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_epoch_j2000_s,
                "sidereon_sgp4_satellite_epoch_j2000_s",
                "out_epoch_j2000_s"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_sgp4_satellite_epoch_j2000_s",
                out,
                "out_epoch_j2000_s",
                satellite,
                "satellite"
            ));
            *out = 0.0;
            let satellite = c_try!(require_ref(
                satellite,
                "sidereon_sgp4_satellite_epoch_j2000_s",
                "satellite"
            ));
            let epoch = satellite.inner.epoch_jd();
            *out = j2000_seconds_from_split(epoch.0, epoch.1);
            SidereonStatus::Ok
        },
    )
}

/// Propagate at minutes since the OMM element epoch into a detached TEME state.
///
/// Safety: satellite is live; out_state points to writable SidereonTemeState storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_propagate_minutes(
    satellite: *const SidereonSgp4Satellite,
    minutes_since_epoch: f64,
    out_state: *mut SidereonTemeState,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sgp4_satellite_propagate_minutes",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_state,
                "sidereon_sgp4_satellite_propagate_minutes",
                "out_state"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_sgp4_satellite_propagate_minutes",
                out,
                "out_state",
                satellite,
                "satellite"
            ));
            *out = SidereonTemeState {
                position_km: [0.0; 3],
                velocity_km_s: [0.0; 3],
            };
            let satellite = c_try!(require_ref(
                satellite,
                "sidereon_sgp4_satellite_propagate_minutes",
                "satellite"
            ));
            match satellite
                .inner
                .propagate(MinutesSinceEpoch(minutes_since_epoch))
            {
                Ok(prediction) => {
                    *out = prediction_to_c(&prediction);
                    SidereonStatus::Ok
                }
                Err(error) => map_sgp4_error("sidereon_sgp4_satellite_propagate_minutes", error),
            }
        },
    )
}

/// Propagate at an exact split Julian date into a detached TEME state.
///
/// Safety: satellite is live; out_state points to writable SidereonTemeState storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_propagate_jd(
    satellite: *const SidereonSgp4Satellite,
    epoch_whole: f64,
    epoch_fraction: f64,
    out_state: *mut SidereonTemeState,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sgp4_satellite_propagate_jd",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_state,
                "sidereon_sgp4_satellite_propagate_jd",
                "out_state"
            ));
            c_try!(reject_output_overlaps_handle(
                "sidereon_sgp4_satellite_propagate_jd",
                out,
                "out_state",
                satellite,
                "satellite"
            ));
            *out = SidereonTemeState {
                position_km: [0.0; 3],
                velocity_km_s: [0.0; 3],
            };
            let satellite = c_try!(require_ref(
                satellite,
                "sidereon_sgp4_satellite_propagate_jd",
                "satellite"
            ));
            let epoch = sidereon_core::astro::sgp4::JulianDate::new(epoch_whole, epoch_fraction);
            match satellite.inner.propagate_jd(epoch) {
                Ok(prediction) => {
                    *out = prediction_to_c(&prediction);
                    SidereonStatus::Ok
                }
                Err(error) => map_sgp4_error("sidereon_sgp4_satellite_propagate_jd", error),
            }
        },
    )
}

/// Release an OMM-initialized SGP4 satellite.
///
/// Safety: satellite is a live handle returned by sidereon_sgp4_satellite_from_omm or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_satellite_free(satellite: *mut SidereonSgp4Satellite) {
    free_boxed(satellite);
}

/// Stateful SGP4 decay latch. Opaque to C. Create with
/// sidereon_sgp4_decay_latch_new and release with
/// sidereon_sgp4_decay_latch_free.
pub struct SidereonSgp4DecayLatch {
    pub(crate) inner: DecayLatch,
}

/// A parsed multi-record CelesTrak/Space-Track TLE file. Opaque to C. Create
/// with sidereon_parse_tle_file and release with sidereon_tle_file_free.
pub struct SidereonTleFile {
    pub(crate) records: Vec<SidereonTleFileRecord>,
    pub(crate) rejected: Vec<sidereon::sgp4::RejectedTleRecord>,
}

/// A TEME state arc from TLE/SGP4 propagation. Opaque to C. Create with
/// sidereon_tle_propagate and release with sidereon_tle_propagation_free.
pub struct SidereonTlePropagation {
    pub(crate) inner: Vec<Prediction>,
}

/// Topocentric look-angle arc from a TLE. Opaque to C. Create with
/// sidereon_tle_look_angles and release with sidereon_look_angles_free.
pub struct SidereonLookAngles {
    pub(crate) inner: Vec<LookAngle>,
}

/// Constellation visibility snapshot at one instant. Opaque to C. Create with
/// sidereon_visible_from_satellites and release with sidereon_visible_list_free.
pub struct SidereonVisibleList {
    pub(crate) inner: Vec<VisibleSatellite>,
}

/// Batched TLE/SGP4 propagation result. Opaque to C. Create with
/// sidereon_propagate_tle_batch and release with
/// sidereon_tle_batch_propagation_free.
pub struct SidereonTleBatchPropagation {
    pub(crate) epoch_count: usize,
    pub(crate) inner: Vec<Vec<Prediction>>,
}

/// Batched topocentric look-angle result. Opaque to C. Create with
/// sidereon_tle_batch_look_angles and release with
/// sidereon_tle_batch_look_angles_free.
pub struct SidereonTleBatchLookAngles {
    pub(crate) epoch_count: usize,
    pub(crate) inner: Vec<Vec<LookAngle>>,
}

/// Batched sub-satellite (ground-track) geodetic result. Opaque to C. Create with
/// sidereon_tle_batch_ground_tracks and release with
/// sidereon_tle_batch_ground_tracks_free.
pub struct SidereonTleBatchGroundTracks {
    pub(crate) epoch_count: usize,
    pub(crate) inner: Vec<Vec<Wgs84Geodetic>>,
}

/// Full-precision satellite pass list. Opaque to C. Create with
/// `sidereon_tle_find_exact_passes` or `sidereon_tle_find_exact_passes_with_validity`
/// and release with `sidereon_exact_pass_list_free`.
pub struct SidereonExactPassList {
    pub(crate) inner: Vec<ExactSatellitePass>,
    pub(crate) degraded: Option<sidereon_core::astro::time::DegradeReason>,
}

/// Batched full-precision satellite pass result. Opaque to C. Create with
/// `sidereon_tle_batch_find_exact_passes` and release with
/// `sidereon_tle_batch_exact_passes_free`.
pub struct SidereonTleBatchExactPasses {
    pub(crate) inner: Vec<Result<Vec<ExactSatellitePass>, RefusedElements>>,
    pub(crate) degraded: Vec<Option<sidereon_core::astro::time::DegradeReason>>,
}

impl SidereonTleBatchExactPasses {
    /// The passes of one satellite, or a failure status for a satellite without a
    /// result.
    fn passes_of(
        &self,
        fn_name: &str,
        satellite_index: usize,
    ) -> Result<&[ExactSatellitePass], SidereonStatus> {
        match self.inner.get(satellite_index) {
            Some(Ok(passes)) => Ok(passes),
            Some(Err(refused)) => {
                set_last_error(format!(
                    "{fn_name}: satellite {satellite_index}: {}",
                    refused.message
                ));
                Err(SidereonStatus::InvalidArgument)
            }
            None => {
                set_last_error(format!(
                    "{fn_name}: satellite_index {satellite_index} out of range"
                ));
                Err(SidereonStatus::InvalidArgument)
            }
        }
    }
}

/// Why one satellite of a batch has no passes: its text and its payload.
pub(crate) struct RefusedElements {
    message: String,
    payload: serde_json::Value,
}

impl From<PassError> for RefusedElements {
    fn from(error: PassError) -> Self {
        Self {
            message: error.to_string(),
            payload: crate::pass_error_value(&error),
        }
    }
}

impl RefusedElements {
    /// Elements refused as a whole, with SGP4 not reached.
    fn unread(field: String, reason: String, message: String) -> Self {
        Self {
            message,
            payload: serde_json::json!({
                "kind": "invalid_input",
                "fields": {"field": field, "reason": reason, "sgp4_code": null},
            }),
        }
    }
}

/// A line pair that holds no element set, in the form of a pass search that
/// refuses its elements: the element by the name it has there, or `elements`.
impl From<sidereon_tle::TleError> for RefusedElements {
    fn from(error: sidereon_tle::TleError) -> Self {
        use sidereon_tle::TleError as E;
        let message = error.to_string();
        let (field, reason) = match error {
            E::InvalidField { field, reason } => {
                let name = match field {
                    "arg_perigee_deg" => "argument_of_perigee_deg",
                    "epoch_day_of_year" => "epoch",
                    "mean_motion" => "mean_motion_rev_per_day",
                    "raan_deg" => "right_ascension_deg",
                    other => other,
                };
                (format!("element.{name}"), reason.to_string())
            }
            _ => ("elements".to_string(), message.clone()),
        };
        Self::unread(field, reason, message)
    }
}

/// Whether a refused pass search concerns the elements of its satellite, so that
/// the other satellites of a batch still have a result.
fn refuses_elements(error: &PassError) -> bool {
    matches!(error, PassError::InvalidInput { field, .. }
        if *field == "elements" || field.starts_with("element."))
}

/// SGP4 operation mode selector. Pass these values as uint32_t opsmode
/// arguments.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTleOpsMode {
    /// AFSPC-compatible mode.
    Afspc = 0,
    /// Improved Vallado mode.
    Improved = 1,
}

/// The engine's default SGP4 operation mode, for callers that take none from
/// their own user. No function that takes an opsmode replaces a value by it: 0
/// is SIDEREON_TLE_OPS_MODE_AFSPC, also in a struct filled with zeros.
#[no_mangle]
pub extern "C" fn sidereon_tle_ops_mode_default() -> SidereonTleOpsMode {
    tle_ops_mode_to_c(OpsMode::default())
}

pub(crate) fn tle_ops_mode_to_c(mode: OpsMode) -> SidereonTleOpsMode {
    match mode {
        OpsMode::Afspc => SidereonTleOpsMode::Afspc,
        OpsMode::Improved => SidereonTleOpsMode::Improved,
    }
}

/// Fixed-size null-terminated TLE line storage. Values returned by Sidereon are
/// always null-terminated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTleLine {
    /// Null-terminated TLE line bytes.
    pub bytes: [c_char; 129],
}

/// Re-encoded TLE line pair.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTleLines {
    /// TLE line 1.
    pub line1: SidereonTleLine,
    /// TLE line 2.
    pub line2: SidereonTleLine,
}

/// One TLE line pair for batch propagation inputs.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTlePair {
    /// Null-terminated TLE line 1.
    pub line1: *const c_char,
    /// Null-terminated TLE line 2.
    pub line2: *const c_char,
}

/// TLE checksum-reading policy. Pass these values as uint32_t policy
/// arguments. Mirrors sidereon_core::astro::tle::TlePolicy.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTlePolicy {
    /// Refuse a column-69 digit that disagrees with the checksum and a column
    /// 69 that is not a digit.
    Strict = 0,
    /// Read both and report each as a checksum warning, as Vallado's
    /// `twoline2rv` reads.
    Lenient = 1,
}

/// What column 69 of a line held when it did not confirm the checksum.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTleChecksumWarningKind {
    /// A digit that differs from the computed checksum; `found` is the digit.
    Mismatch = 0,
    /// A character other than a digit; `found` is its byte.
    NotDigit = 1,
    /// The line ends before column 69, so it carries no checksum; `found` is 0.
    Missing = 2,
}

/// A line whose column 69 did not confirm its checksum.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTleChecksumWarning {
    /// TLE line number, 1 or 2.
    pub line_number: u8,
    /// What column 69 held.
    pub kind: SidereonTleChecksumWarningKind,
    /// The digit (MISMATCH) or byte (NOT_DIGIT) found in column 69; 0 for
    /// MISSING.
    pub found: u8,
    /// Checksum recomputed from columns 1 through 68 (or as many as the line
    /// has).
    pub computed: u8,
}

/// Why a stretch of a TLE file did not become a satellite. Mirrors
/// sidereon_core::astro::sgp4::TleRecordIssue.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTleRecordIssue {
    /// A line 1 and line 2 whose element set the TLE grammar, the checksum
    /// policy, or SGP4 initialization refused.
    Invalid = 0,
    /// A line 1 with no line 2 after it.
    MissingLine2 = 1,
    /// A line 2 with no line 1 before it.
    OrphanLine2 = 2,
    /// A name line not followed by an element set.
    OrphanName = 3,
}

/// One rejected stretch of a TLE file.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTleRejectedRecord {
    /// One-based line number of the first rejected line: the name line when
    /// the record had one, otherwise its line 1 or line 2.
    pub line_number: usize,
    /// Why the lines were rejected.
    pub issue: SidereonTleRecordIssue,
}

/// Parsed TLE element fields exposed as read-only metadata.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTleMetadata {
    /// Null-terminated NORAD catalog number.
    pub catalog_number: [c_char; 32],
    /// Null-terminated classification string.
    pub classification: [c_char; 32],
    /// Null-terminated international designator.
    pub international_designator: [c_char; 32],
    /// Four-digit epoch year.
    pub epoch_year: i32,
    /// Fractional day-of-year of the epoch.
    pub epoch_day_of_year: f64,
    /// Inclination in degrees.
    pub inclination_deg: f64,
    /// Right ascension of the ascending node in degrees.
    pub raan_deg: f64,
    /// Orbital eccentricity.
    pub eccentricity: f64,
    /// Argument of perigee in degrees.
    pub arg_perigee_deg: f64,
    /// Mean anomaly at epoch in degrees.
    pub mean_anomaly_deg: f64,
    /// Mean motion in revolutions per day.
    pub mean_motion_rev_per_day: f64,
    /// First derivative of mean motion in revolutions per day squared.
    pub mean_motion_dot: f64,
    /// Second derivative of mean motion in revolutions per day cubed.
    pub mean_motion_double_dot: f64,
    /// B* drag term in TLE convention.
    pub bstar: f64,
    /// Whether line 1 states an ephemeris type (the field may be blank).
    pub has_ephemeris_type: bool,
    /// Ephemeris type from line 1, zero when blank.
    pub ephemeris_type: i32,
    /// Whether line 1 states an element set number.
    pub has_elset_number: bool,
    /// Element set number from line 1, zero when blank.
    pub elset_number: i32,
    /// Whether line 2 states a revolution number.
    pub has_rev_number: bool,
    /// Revolution number at epoch, zero when blank.
    pub rev_number: i32,
}

/// WGS84 ground station with latitude/longitude in degrees and altitude in
/// meters.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonGroundStation {
    /// Geodetic latitude in degrees.
    pub latitude_deg: f64,
    /// Geodetic longitude in degrees.
    pub longitude_deg: f64,
    /// Altitude above WGS84 in meters.
    pub altitude_m: f64,
}

/// One TEME Cartesian state from SGP4.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTemeState {
    /// TEME position in kilometers.
    pub position_km: [f64; 3],
    /// TEME velocity in kilometers per second.
    pub velocity_km_s: [f64; 3],
}

/// One topocentric look angle.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonLookAngle {
    /// Azimuth in degrees clockwise from north.
    pub azimuth_deg: f64,
    /// Elevation in degrees above the horizon.
    pub elevation_deg: f64,
    /// Slant range in kilometers.
    pub range_km: f64,
}

/// Dense pass-finder options. Initialize with
/// sidereon_pass_finder_options_init before overriding fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPassFinderOptions {
    /// Elevation mask in degrees.
    pub elevation_mask_deg: f64,
    /// Longest sampling step in seconds.
    pub step_seconds: f64,
    /// Zero selects orbital-period sampling with 0.5 s refinement, the default.
    /// A positive tolerance selects dense sampling with bisection to this many
    /// seconds.
    ///
    /// The default search finds dips below the mask between two maxima, and for
    /// satellites of at most six revolutions per day at apogee also dips and
    /// short passes between two of its samples. It can miss those of at most
    /// 0.5 s. A positive tolerance can miss dips and short passes of any length
    /// that lie between two of its samples; a smaller `step_seconds` finds them.
    pub time_tolerance_s: f64,
}

/// One pass over a ground station.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatellitePass {
    /// Acquisition of signal, UTC unix microseconds.
    pub aos_unix_us: i64,
    /// Loss of signal, UTC unix microseconds.
    pub los_unix_us: i64,
    /// Culmination time, UTC unix microseconds.
    pub culmination_unix_us: i64,
    /// Elevation at culmination in degrees.
    pub max_elevation_deg: f64,
    /// Pass duration in seconds.
    pub duration_s: f64,
}

/// ABI version for `SidereonExactPassOptionsV1`.
pub const SIDEREON_EXACT_PASS_OPTIONS_V1_ABI: u32 = 1;

/// Versioned full-precision pass-finder options. Initialize with
/// `sidereon_exact_pass_options_v1_init` before overriding fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonExactPassOptionsV1 {
    /// ABI version; must be `SIDEREON_EXACT_PASS_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// Elevation mask in degrees.
    pub elevation_mask_deg: f64,
    /// Longest sampling step in seconds.
    pub step_seconds: f64,
    /// Zero selects the default exact event-finder search. A positive tolerance
    /// selects dense sampling with bisection to this many seconds.
    ///
    /// The default search finds dips below the mask between two maxima, and for
    /// satellites of at most six revolutions per day at apogee also dips and
    /// short passes between two of its samples. It can miss those of at most
    /// 0.5 s. A positive tolerance can miss dips and short passes of any length
    /// that lie between two of its samples; a smaller `step_seconds` finds them.
    pub time_tolerance_s: f64,
    /// UT1 validity mode: false selects Strict (refuses instants outside the
    /// UT1 table), true selects Permissive (falls back to long-term UT1 and
    /// reports the departure via `sidereon_exact_pass_list_ut1_degraded`).
    pub permissive_ut1: bool,
}

/// ABI version for `SidereonLookAngleOptionsV1`.
pub const SIDEREON_LOOK_ANGLE_OPTIONS_V1_ABI: u32 = 1;

/// Versioned look-angle validity options. Initialize with
/// `sidereon_look_angle_options_v1_init` before overriding fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonLookAngleOptionsV1 {
    /// ABI version; must be `SIDEREON_LOOK_ANGLE_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// UT1 validity mode: false selects Strict (default), true selects Permissive.
    pub permissive_ut1: bool,
}

/// One full-precision pass over a ground station, mirroring
/// `sidereon_core::astro::passes::ExactSatellitePass`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonExactSatellitePass {
    /// Acquisition of signal as a scale-tagged full-precision instant.
    pub aos: SidereonClockEpoch,
    /// Loss of signal as a scale-tagged full-precision instant.
    pub los: SidereonClockEpoch,
    /// Culmination time as a scale-tagged full-precision instant.
    pub culmination: SidereonClockEpoch,
    /// Elevation at culmination in degrees.
    pub max_elevation_deg: f64,
}

pub(crate) fn exact_satellite_pass_to_c(pass: &ExactSatellitePass) -> SidereonExactSatellitePass {
    SidereonExactSatellitePass {
        aos: crate::rinex_clock::instant_to_clock_epoch(&pass.aos),
        los: crate::rinex_clock::instant_to_clock_epoch(&pass.los),
        culmination: crate::rinex_clock::instant_to_clock_epoch(&pass.culmination),
        max_elevation_deg: pass.max_elevation_deg,
    }
}

pub(crate) unsafe fn exact_pass_options_v1_from_c(
    fn_name: &str,
    options: *const SidereonExactPassOptionsV1,
) -> Result<(PassFinderOptions, sidereon_core::astro::time::ValidityMode), SidereonStatus> {
    let Some(opts) = options.as_ref() else {
        return Ok((
            PassFinderOptions::default(),
            sidereon_core::astro::time::ValidityMode::Strict,
        ));
    };
    if opts.abi_version != SIDEREON_EXACT_PASS_OPTIONS_V1_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonExactPassOptionsV1 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let core_opts = PassFinderOptions::default()
        .with_elevation_mask_deg(opts.elevation_mask_deg)
        .with_coarse_step_seconds(opts.step_seconds)
        .with_time_tolerance_seconds(opts.time_tolerance_s);
    let mode = if opts.permissive_ut1 {
        sidereon_core::astro::time::ValidityMode::Permissive
    } else {
        sidereon_core::astro::time::ValidityMode::Strict
    };
    Ok((core_opts, mode))
}

pub(crate) unsafe fn look_angle_options_v1_from_c(
    fn_name: &str,
    options: *const SidereonLookAngleOptionsV1,
) -> Result<sidereon_core::astro::time::ValidityMode, SidereonStatus> {
    let Some(opts) = options.as_ref() else {
        return Ok(sidereon_core::astro::time::ValidityMode::Strict);
    };
    if opts.abi_version != SIDEREON_LOOK_ANGLE_OPTIONS_V1_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonLookAngleOptionsV1 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(if opts.permissive_ut1 {
        sidereon_core::astro::time::ValidityMode::Permissive
    } else {
        sidereon_core::astro::time::ValidityMode::Strict
    })
}

unsafe fn clock_epochs_from_c(
    fn_name: &str,
    instants: *const SidereonClockEpoch,
    instant_count: usize,
) -> Result<Vec<Instant>, SidereonStatus> {
    let raw = require_slice(instants, instant_count, fn_name, "instants")?;
    validate_element_count::<Instant>(fn_name, "instant_count", raw.len())?;
    let mut out = Vec::with_capacity(raw.len());
    for (idx, epoch) in raw.iter().enumerate() {
        out.push(crate::rinex_clock::clock_epoch_from_c(
            fn_name,
            &format!("instants[{idx}]"),
            epoch,
        )?);
    }
    Ok(out)
}

/// The element set of each line pair, or why the pair holds none. Only a NULL line
/// is an error of the call.
unsafe fn tle_pair_elements_from_c(
    fn_name: &str,
    tles: *const SidereonTlePair,
    tle_count: usize,
) -> Result<Vec<Result<sidereon::sgp4::ElementSet, RefusedElements>>, SidereonStatus> {
    let raw_tles = require_slice(tles, tle_count, fn_name, "tles")?;
    validate_element_count::<sidereon::sgp4::ElementSet>(fn_name, "tle_count", raw_tles.len())?;
    let mut elements = Vec::with_capacity(raw_tles.len());
    for (idx, row) in raw_tles.iter().enumerate() {
        for (name, line) in [("line1", row.line1), ("line2", row.line2)] {
            if line.is_null() {
                set_last_error(format!("{fn_name}: null tles[{idx}].{name}"));
                return Err(SidereonStatus::NullPointer);
            }
        }
        let text = |name: &str, line| {
            crate::bounded_c_text(line, MAX_TLE_LINE_BYTES).map_err(|(_, reason)| {
                let reason = format!("{name} {reason}");
                RefusedElements::unread("elements".into(), reason.clone(), reason)
            })
        };
        elements.push(text("line 1", row.line1).and_then(|line1| {
            let line2 = text("line 2", row.line2)?;
            sidereon_tle::parse(&line1, &line2)
                .and_then(|tle| tle.elements.to_element_set())
                .map_err(RefusedElements::from)
        }));
    }
    Ok(elements)
}

/// One satellite visible above the elevation mask at a single instant.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonVisibleSatellite {
    /// Null-terminated caller-supplied satellite id (the matching `ids[i]` passed
    /// to sidereon_visible_from_satellites). That input is bounded to at most
    /// MAX_VISIBLE_ID_BYTES (64) bytes, so it always fits this buffer without
    /// truncation. The buffer length is VISIBLE_ID_C_BYTES (MAX_VISIBLE_ID_BYTES
    /// + 1).
    pub catalog_number: [c_char; 65],
    /// Azimuth in degrees clockwise from north.
    pub azimuth_deg: f64,
    /// Elevation in degrees above the horizon.
    pub elevation_deg: f64,
    /// Slant range in kilometers.
    pub range_km: f64,
    /// TEME position in kilometers.
    pub position_km: [f64; 3],
}

/// Parse a TLE line pair and initialize an SGP4 satellite. opsmode is one of
/// SidereonTleOpsMode_* encoded as uint32_t. On success writes a newly owned
/// handle to *out_tle. Release it with sidereon_tle_free.
///
/// Safety: line1 and line2 must be null-terminated within 128 bytes; out_tle
/// must point to storage for a SidereonTle*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_load(
    line1: *const c_char,
    line2: *const c_char,
    opsmode: u32,
    out_tle: *mut *mut SidereonTle,
) -> SidereonStatus {
    ffi_boundary("sidereon_tle_load", SidereonStatus::Panic, || {
        let out_tle = c_try!(require_out(out_tle, "sidereon_tle_load", "out_tle"));
        *out_tle = ptr::null_mut();
        let tle = c_try!(parse_tle_handle(
            "sidereon_tle_load",
            line1,
            line2,
            opsmode,
            TlePolicy::Strict
        ));
        write_boxed_handle(out_tle, tle);
        SidereonStatus::Ok
    })
}

/// Parse a TLE line pair under `policy`, a SidereonTlePolicy value, and
/// initialize an SGP4 satellite. SIDEREON_TLE_POLICY_LENIENT reads a
/// column-69 checksum that disagrees or is not a digit and reports it through
/// sidereon_tle_checksum_warnings; sidereon_tle_load refuses both. On success
/// writes a newly owned handle to *out_tle. Release it with sidereon_tle_free.
///
/// Safety: line1 and line2 must be null-terminated within 128 bytes; out_tle
/// must point to storage for a SidereonTle*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_load_with_policy(
    line1: *const c_char,
    line2: *const c_char,
    opsmode: u32,
    policy: u32,
    out_tle: *mut *mut SidereonTle,
) -> SidereonStatus {
    let fn_name = "sidereon_tle_load_with_policy";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out_tle = c_try!(require_out(out_tle, fn_name, "out_tle"));
        *out_tle = ptr::null_mut();
        let policy = c_try!(tle_policy_from_c(fn_name, policy));
        let tle = c_try!(parse_tle_handle(fn_name, line1, line2, opsmode, policy));
        write_boxed_handle(out_tle, tle);
        SidereonStatus::Ok
    })
}

/// Re-encode the parsed TLE elements as two null-terminated TLE lines. A handle without
/// lines is refused; sidereon_tle_encode writes lines from own values.
///
/// Safety: tle must be a live handle; out_lines must point to a
/// SidereonTleLines.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_to_lines(
    tle: *const SidereonTle,
    out_lines: *mut SidereonTleLines,
) -> SidereonStatus {
    ffi_boundary("sidereon_tle_to_lines", SidereonStatus::Panic, || {
        let out_lines = c_try!(require_out(out_lines, "sidereon_tle_to_lines", "out_lines"));
        *out_lines = SidereonTleLines {
            line1: SidereonTleLine {
                bytes: [0; TLE_LINE_C_BYTES],
            },
            line2: SidereonTleLine {
                bytes: [0; TLE_LINE_C_BYTES],
            },
        };
        let tle = c_try!(require_ref(tle, "sidereon_tle_to_lines", "tle"));
        let elements = c_try!(tle.line_elements("sidereon_tle_to_lines"));
        let (line1, line2) = c_try!(sidereon_tle::encode(elements).map_err(|err| {
            set_last_error(format!("sidereon_tle_to_lines: {err}"));
            SidereonStatus::InvalidArgument
        }));
        *out_lines = SidereonTleLines {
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

/// Copy parsed TLE metadata into *out_metadata.
///
/// Safety: tle must be a live handle; out_metadata must point to a
/// SidereonTleMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_metadata(
    tle: *const SidereonTle,
    out_metadata: *mut SidereonTleMetadata,
) -> SidereonStatus {
    ffi_boundary("sidereon_tle_metadata", SidereonStatus::Panic, || {
        let out_metadata = c_try!(require_out(
            out_metadata,
            "sidereon_tle_metadata",
            "out_metadata"
        ));
        *out_metadata = SidereonTleMetadata {
            catalog_number: [0; TLE_FIELD_C_BYTES],
            classification: [0; TLE_FIELD_C_BYTES],
            international_designator: [0; TLE_FIELD_C_BYTES],
            epoch_year: 0,
            epoch_day_of_year: 0.0,
            inclination_deg: 0.0,
            raan_deg: 0.0,
            eccentricity: 0.0,
            arg_perigee_deg: 0.0,
            mean_anomaly_deg: 0.0,
            mean_motion_rev_per_day: 0.0,
            mean_motion_dot: 0.0,
            mean_motion_double_dot: 0.0,
            bstar: 0.0,
            has_ephemeris_type: false,
            ephemeris_type: 0,
            has_elset_number: false,
            elset_number: 0,
            has_rev_number: false,
            rev_number: 0,
        };
        let tle = c_try!(require_ref(tle, "sidereon_tle_metadata", "tle"));
        let elements = c_try!(tle.line_elements("sidereon_tle_metadata"));
        *out_metadata = tle_metadata_to_c(elements);
        SidereonStatus::Ok
    })
}

/// Copy advisory TLE checksum warnings. Uses the variable-length output
/// contract documented at the top of the header.
///
/// Safety: tle must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_checksum_warnings(
    tle: *const SidereonTle,
    out: *mut SidereonTleChecksumWarning,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [tle]);
    ffi_boundary(
        "sidereon_tle_checksum_warnings",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_tle_checksum_warnings",
                out_written,
                out_required
            ));
            let tle = c_try!(require_ref(tle, "sidereon_tle_checksum_warnings", "tle"));
            let warnings: Vec<SidereonTleChecksumWarning> = tle
                .checksum_warnings
                .iter()
                .map(checksum_warning_to_c)
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_tle_checksum_warnings",
                "out",
                &warnings,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Parse a multi-record CelesTrak/Space-Track TLE file into N initialized
/// satellites under the strict checksum policy. text must point to text_len
/// readable UTF-8 bytes (the whole file); opsmode is one of
/// SidereonTleOpsMode_* encoded as uint32_t. Handles bare 2-line sets, 3-line
/// name+line1+line2 sets, and CelesTrak "0 NAME" name lines; CRLF endings,
/// blank lines, and surrounding whitespace are tolerated. Every element set
/// that reads is kept, and every other non-blank line is reported as a
/// rejected record (sidereon_tle_file_rejected) with its line and reason: an
/// element set the grammar, checksum policy or SGP4 initialization refused, a
/// line 1 without a line 2, a stray line 2, or a name line with no element
/// set. On success writes a newly owned handle to *out_file. Release it with
/// sidereon_tle_file_free.
///
/// Safety: text must point to text_len readable bytes or be NULL when text_len
/// is 0; out_file must point to storage for a SidereonTleFile*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_parse_tle_file(
    text: *const u8,
    text_len: usize,
    opsmode: u32,
    out_file: *mut *mut SidereonTleFile,
) -> SidereonStatus {
    ffi_boundary("sidereon_parse_tle_file", SidereonStatus::Panic, || {
        parse_tle_file_body(
            "sidereon_parse_tle_file",
            text,
            text_len,
            opsmode,
            TlePolicy::Strict,
            out_file,
        )
    })
}

/// Parse a multi-record TLE file as sidereon_parse_tle_file does, under
/// `policy`, a SidereonTlePolicy value. Under SIDEREON_TLE_POLICY_LENIENT a
/// column-69 checksum that disagrees or is not a digit is read and reported
/// in the record's checksum warnings instead of rejecting the record.
///
/// Safety: as for sidereon_parse_tle_file.
#[no_mangle]
pub unsafe extern "C" fn sidereon_parse_tle_file_with_policy(
    text: *const u8,
    text_len: usize,
    opsmode: u32,
    policy: u32,
    out_file: *mut *mut SidereonTleFile,
) -> SidereonStatus {
    let fn_name = "sidereon_parse_tle_file_with_policy";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        if !out_file.is_null() {
            *out_file = ptr::null_mut();
        }
        let policy = c_try!(tle_policy_from_c(fn_name, policy));
        parse_tle_file_body(fn_name, text, text_len, opsmode, policy, out_file)
    })
}

unsafe fn parse_tle_file_body(
    fn_name: &str,
    text: *const u8,
    text_len: usize,
    opsmode: u32,
    policy: TlePolicy,
    out_file: *mut *mut SidereonTleFile,
) -> SidereonStatus {
    let out_file = c_try!(require_out(out_file, fn_name, "out_file"));
    *out_file = ptr::null_mut();
    let bytes = c_try!(require_slice(text, text_len, fn_name, "text"));
    let text = match str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => {
            set_last_error(format!("{fn_name}: text is not valid UTF-8"));
            return SidereonStatus::InvalidToken;
        }
    };
    let mode = c_try!(tle_ops_mode_from_c(fn_name, opsmode));
    let parsed = sidereon::sgp4::parse_tle_file_with_policy(text, mode, policy);
    let mut records = Vec::with_capacity(parsed.satellites.len());
    for named in parsed.satellites {
        records.push(c_try!(named_satellite_to_record(fn_name, named)));
    }
    write_boxed_handle(
        out_file,
        SidereonTleFile {
            records,
            rejected: parsed.rejected,
        },
    );
    SidereonStatus::Ok
}

/// Copy rejected record `index` of a TLE file into *out_record. Its name line
/// is read with sidereon_tle_file_rejected_name and, for an INVALID record,
/// the refusal with sidereon_tle_file_rejected_error.
///
/// Safety: file must be a live handle; out_record must point to a
/// SidereonTleRejectedRecord.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_rejected(
    file: *const SidereonTleFile,
    index: usize,
    out_record: *mut SidereonTleRejectedRecord,
) -> SidereonStatus {
    let fn_name = "sidereon_tle_file_rejected";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_record, fn_name, "out_record"));
        *out = SidereonTleRejectedRecord {
            line_number: 0,
            issue: SidereonTleRecordIssue::Invalid,
        };
        let file = c_try!(require_ref(file, fn_name, "file"));
        let record = c_try!(tle_rejected_at(fn_name, file, index));
        *out = SidereonTleRejectedRecord {
            line_number: record.line_number,
            issue: match record.issue {
                sidereon::sgp4::TleRecordIssue::Invalid(_) => SidereonTleRecordIssue::Invalid,
                sidereon::sgp4::TleRecordIssue::MissingLine2 => {
                    SidereonTleRecordIssue::MissingLine2
                }
                sidereon::sgp4::TleRecordIssue::OrphanLine2 => SidereonTleRecordIssue::OrphanLine2,
                sidereon::sgp4::TleRecordIssue::OrphanName => SidereonTleRecordIssue::OrphanName,
            },
        };
        SidereonStatus::Ok
    })
}

/// Copy the name line of rejected record `index` (not null-terminated, empty
/// when the record had none) under the variable-length output contract.
///
/// Safety: file must be a live handle; out points to len writable bytes or is
/// NULL when len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_rejected_name(
    file: *const SidereonTleFile,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [file]);
    let fn_name = "sidereon_tle_file_rejected_name";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let file = c_try!(require_ref(file, fn_name, "file"));
        let record = c_try!(tle_rejected_at(fn_name, file, index));
        c_try!(copy_prefix_to_c(
            fn_name,
            "out",
            record.name.as_bytes(),
            out,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Copy the refusal of rejected record `index` (not null-terminated) under
/// the variable-length output contract. Empty for a record whose issue is not
/// SIDEREON_TLE_RECORD_ISSUE_INVALID.
///
/// Safety: as for sidereon_tle_file_rejected_name.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_rejected_error(
    file: *const SidereonTleFile,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [file]);
    let fn_name = "sidereon_tle_file_rejected_error";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let file = c_try!(require_ref(file, fn_name, "file"));
        let record = c_try!(tle_rejected_at(fn_name, file, index));
        let text = match &record.issue {
            sidereon::sgp4::TleRecordIssue::Invalid(err) => err.to_string(),
            _ => String::new(),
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
    })
}

/// Write the one-based line number of record `index`'s line 1 in the file
/// text to *out_line_number.
///
/// Safety: file must be a live handle; out_line_number must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_line_number(
    file: *const SidereonTleFile,
    index: usize,
    out_line_number: *mut usize,
) -> SidereonStatus {
    let fn_name = "sidereon_tle_file_line_number";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_line_number, fn_name, "out_line_number"));
        *out = 0;
        let file = c_try!(require_ref(file, fn_name, "file"));
        let Some(record) = file.records.get(index) else {
            set_last_error(format!(
                "{fn_name}: index {index} out of range ({} records)",
                file.records.len()
            ));
            return SidereonStatus::InvalidArgument;
        };
        *out = record.line_number;
        SidereonStatus::Ok
    })
}

fn tle_rejected_at<'a>(
    fn_name: &str,
    file: &'a SidereonTleFile,
    index: usize,
) -> Result<&'a sidereon::sgp4::RejectedTleRecord, SidereonStatus> {
    file.rejected.get(index).ok_or_else(|| {
        set_last_error(format!(
            "{fn_name}: index {index} out of range ({} rejected records)",
            file.rejected.len()
        ));
        SidereonStatus::InvalidArgument
    })
}

/// Write the number of successfully parsed satellites in a TLE file to
/// *out_count.
///
/// Safety: file must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_count(
    file: *const SidereonTleFile,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary("sidereon_tle_file_count", SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(
            out_count,
            "sidereon_tle_file_count",
            "out_count"
        ));
        *out_count = 0;
        let file = c_try!(require_ref(file, "sidereon_tle_file_count", "file"));
        *out_count = file.records.len();
        SidereonStatus::Ok
    })
}

/// Write the number of rejected records (sidereon_tle_file_rejected) to
/// *out_skipped. An empty file (count == 0, skipped == 0) is thus
/// distinguishable from a fully corrupt one (count == 0, skipped > 0).
///
/// Safety: file must be a live handle; out_skipped must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_skipped(
    file: *const SidereonTleFile,
    out_skipped: *mut usize,
) -> SidereonStatus {
    ffi_boundary("sidereon_tle_file_skipped", SidereonStatus::Panic, || {
        let out_skipped = c_try!(require_out(
            out_skipped,
            "sidereon_tle_file_skipped",
            "out_skipped"
        ));
        *out_skipped = 0;
        let file = c_try!(require_ref(file, "sidereon_tle_file_skipped", "file"));
        *out_skipped = file.rejected.len();
        SidereonStatus::Ok
    })
}

/// Copy the name line for the record at index into buf as a null-terminated C
/// string. Writes the total number of bytes required (including the
/// terminator) to *out_required. Pass buf NULL with len 0 to query the size;
/// the name is empty for a bare 2-line set, for which out_required is 1. If len
/// is nonzero but smaller than out_required, returns InvalidArgument and leaves
/// buf null-terminated (empty) when len is positive.
///
/// Safety: file must be a live handle; buf must point to at least len writable
/// bytes or be NULL when len is 0; out_required must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_name(
    file: *const SidereonTleFile,
    index: usize,
    buf: *mut c_char,
    len: usize,
    out_required: *mut usize,
) -> SidereonStatus {
    ffi_boundary("sidereon_tle_file_name", SidereonStatus::Panic, || {
        let out_required = c_try!(require_out(
            out_required,
            "sidereon_tle_file_name",
            "out_required"
        ));
        *out_required = 0;
        if !buf.is_null() && len > 0 {
            *buf = 0;
        }
        let file = c_try!(require_ref(file, "sidereon_tle_file_name", "file"));
        let record = match file.records.get(index) {
            Some(record) => record,
            None => {
                set_last_error(format!(
                    "sidereon_tle_file_name: index {index} out of range ({} records)",
                    file.records.len()
                ));
                return SidereonStatus::InvalidArgument;
            }
        };
        let name = record.name.as_bytes();
        let required = name.len() + 1;
        *out_required = required;
        if buf.is_null() {
            if len == 0 {
                return SidereonStatus::Ok;
            }
            set_last_error("sidereon_tle_file_name: null buf".to_string());
            return SidereonStatus::NullPointer;
        }
        if len < required {
            set_last_error(format!(
                "sidereon_tle_file_name: buf needs room for {required} bytes"
            ));
            return SidereonStatus::InvalidArgument;
        }
        ptr::copy_nonoverlapping(name.as_ptr().cast::<c_char>(), buf, name.len());
        *buf.add(name.len()) = 0;
        SidereonStatus::Ok
    })
}

/// Write a newly owned, independent copy of the TLE handle for the record at
/// index to *out_tle. The returned handle can be used with any sidereon_tle_*
/// entry point (propagation, look-angles, metadata) and outlives the file; it
/// must be released with sidereon_tle_free.
///
/// Safety: file must be a live handle; out_tle must point to storage for a
/// SidereonTle*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_satellite(
    file: *const SidereonTleFile,
    index: usize,
    out_tle: *mut *mut SidereonTle,
) -> SidereonStatus {
    ffi_boundary("sidereon_tle_file_satellite", SidereonStatus::Panic, || {
        let out_tle = c_try!(require_out(
            out_tle,
            "sidereon_tle_file_satellite",
            "out_tle"
        ));
        *out_tle = ptr::null_mut();
        let file = c_try!(require_ref(file, "sidereon_tle_file_satellite", "file"));
        let record = match file.records.get(index) {
            Some(record) => record,
            None => {
                set_last_error(format!(
                    "sidereon_tle_file_satellite: index {index} out of range ({} records)",
                    file.records.len()
                ));
                return SidereonStatus::InvalidArgument;
            }
        };
        write_boxed_handle(out_tle, record.tle.clone());
        SidereonStatus::Ok
    })
}

/// Propagate a TLE over UTC unix-microsecond epochs. On success writes a newly
/// owned arc handle to *out_propagation. Release it with
/// sidereon_tle_propagation_free.
///
/// Safety: tle must be a live handle; epochs_unix_us must point to epoch_count
/// int64_t values; out_propagation must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_propagate(
    tle: *const SidereonTle,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    out_propagation: *mut *mut SidereonTlePropagation,
) -> SidereonStatus {
    ffi_boundary("sidereon_tle_propagate", SidereonStatus::Panic, || {
        let out_propagation = c_try!(require_out(
            out_propagation,
            "sidereon_tle_propagate",
            "out_propagation"
        ));
        *out_propagation = ptr::null_mut();
        let tle = c_try!(require_ref(tle, "sidereon_tle_propagate", "tle"));
        let instants = c_try!(unix_instants_from_c(
            "sidereon_tle_propagate",
            epochs_unix_us,
            epoch_count,
        ));
        let inner = c_try!(propagate_teme_arc(&tle.satellite, &instants)
            .map_err(|err| map_sgp4_error("sidereon_tle_propagate", err)));
        write_boxed_handle(out_propagation, SidereonTlePropagation { inner });
        SidereonStatus::Ok
    })
}

/// Propagate one TLE at minutes since element epoch using a decay latch.
///
/// The latch records the first decay-like SGP4 failure and rejects later
/// requests at the same or later epoch without returning a raw post-decay state.
/// Use sidereon_tle_propagate for the existing stateless UTC arc path.
///
/// Safety: tle and latch must be live handles; out_state must point to a
/// SidereonTemeState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_propagate_with_decay_latch(
    tle: *const SidereonTle,
    minutes_since_epoch: f64,
    latch: *mut SidereonSgp4DecayLatch,
    out_state: *mut SidereonTemeState,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_tle_propagate_with_decay_latch",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_state,
                "sidereon_tle_propagate_with_decay_latch",
                "out_state"
            ));
            *out = SidereonTemeState {
                position_km: [0.0; 3],
                velocity_km_s: [0.0; 3],
            };
            let tle = c_try!(require_ref(
                tle,
                "sidereon_tle_propagate_with_decay_latch",
                "tle"
            ));
            let latch = c_try!(require_mut(
                latch,
                "sidereon_tle_propagate_with_decay_latch",
                "latch"
            ));
            match tle.satellite.propagate_with_decay_latch(
                MinutesSinceEpoch(minutes_since_epoch),
                &mut latch.inner,
            ) {
                Ok(prediction) => {
                    *out = prediction_to_c(&prediction);
                    SidereonStatus::Ok
                }
                Err(err) => map_decay_latched_error("sidereon_tle_propagate_with_decay_latch", err),
            }
        },
    )
}

/// Write the number of epochs in a TLE propagation arc to *out_count.
///
/// Safety: propagation must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_propagation_epoch_count(
    propagation: *const SidereonTlePropagation,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_tle_propagation_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_tle_propagation_epoch_count",
                "out_count"
            ));
            *out_count = 0;
            let propagation = c_try!(require_ref(
                propagation,
                "sidereon_tle_propagation_epoch_count",
                "propagation"
            ));
            *out_count = propagation.inner.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy TEME states from a TLE propagation arc. Uses the variable-length output
/// contract documented at the top of the header.
///
/// Safety: propagation must be a live handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_propagation_states(
    propagation: *const SidereonTlePropagation,
    out: *mut SidereonTemeState,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [propagation]);
    ffi_boundary(
        "sidereon_tle_propagation_states",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_tle_propagation_states",
                out_written,
                out_required
            ));
            let propagation = c_try!(require_ref(
                propagation,
                "sidereon_tle_propagation_states",
                "propagation"
            ));
            let states: Vec<SidereonTemeState> =
                propagation.inner.iter().map(prediction_to_c).collect();
            c_try!(copy_prefix_to_c(
                "sidereon_tle_propagation_states",
                "out",
                &states,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Compute topocentric look angles from a TLE over UTC unix-microsecond epochs.
/// On success writes a newly owned handle to *out_look_angles. Release it with
/// sidereon_look_angles_free.
///
/// Safety: tle must be a live handle; station must point to a
/// SidereonGroundStation; epochs_unix_us must point to epoch_count values;
/// out_look_angles must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_look_angles(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    out_look_angles: *mut *mut SidereonLookAngles,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_tle_look_angles", SidereonStatus::Panic, || {
        let out_look_angles = c_try!(require_out(
            out_look_angles,
            "sidereon_tle_look_angles",
            "out_look_angles"
        ));
        *out_look_angles = ptr::null_mut();
        let tle = c_try!(require_ref(tle, "sidereon_tle_look_angles", "tle"));
        let station = c_try!(require_ref(station, "sidereon_tle_look_angles", "station"));
        let instants = c_try!(unix_instants_from_c(
            "sidereon_tle_look_angles",
            epochs_unix_us,
            epoch_count,
        ));
        let inner =
            c_try!(
                look_angle_arc(&tle.satellite, ground_station_from_c(station), &instants)
                    .map_err(|err| map_look_angle_error("sidereon_tle_look_angles", err))
            );
        write_boxed_handle(out_look_angles, SidereonLookAngles { inner });
        SidereonStatus::Ok
    })
}

/// Write the number of epochs in a look-angle arc to *out_count.
///
/// Safety: look_angles must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_look_angles_epoch_count(
    look_angles: *const SidereonLookAngles,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_look_angles_epoch_count",
        SidereonStatus::Panic,
        || {
            let out_count = c_try!(require_out(
                out_count,
                "sidereon_look_angles_epoch_count",
                "out_count"
            ));
            *out_count = 0;
            let look_angles = c_try!(require_ref(
                look_angles,
                "sidereon_look_angles_epoch_count",
                "look_angles"
            ));
            *out_count = look_angles.inner.len();
            SidereonStatus::Ok
        },
    )
}

/// Copy look-angle rows. Uses the variable-length output contract documented
/// at the top of the header.
///
/// Safety: look_angles must be a live handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_look_angles_values(
    look_angles: *const SidereonLookAngles,
    out: *mut SidereonLookAngle,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [look_angles]);
    ffi_boundary("sidereon_look_angles_values", SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            "sidereon_look_angles_values",
            out_written,
            out_required
        ));
        let look_angles = c_try!(require_ref(
            look_angles,
            "sidereon_look_angles_values",
            "look_angles"
        ));
        let values: Vec<SidereonLookAngle> =
            look_angles.inner.iter().map(look_angle_to_c).collect();
        c_try!(copy_prefix_to_c(
            "sidereon_look_angles_values",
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

/// Find passes over a ground station within [start_unix_us, end_unix_us).
/// A window that ends before it starts is refused; one with equal ends holds no
/// pass. Elements that SGP4 refuses, and a satellite that has no SGP4 state
/// anywhere in the window, are errors too and never an empty list.
/// options may be NULL for defaults; time_tolerance_s there says which dips and
/// short passes a search can miss. On success writes a newly owned pass-list
/// handle to *out_passes. Release it with sidereon_pass_list_free.
/// A search of more than `1e8` sampling steps is refused.
///
/// Safety: tle must be a live handle; station must point to a
/// SidereonGroundStation; out_passes must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_find_passes(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonPassFinderOptions,
    out_passes: *mut *mut SidereonPassList,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_tle_find_passes", SidereonStatus::Panic, || {
        let out_passes = c_try!(require_out(
            out_passes,
            "sidereon_tle_find_passes",
            "out_passes"
        ));
        *out_passes = ptr::null_mut();
        let tle = c_try!(require_ref(tle, "sidereon_tle_find_passes", "tle"));
        let station = c_try!(require_ref(station, "sidereon_tle_find_passes", "station"));
        let options = c_try!(pass_finder_options_from_c(
            "sidereon_tle_find_passes",
            options
        ));
        let inner = c_try!(find_passes_for_satellite(
            &tle.satellite,
            ground_station_from_c(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            options,
        )
        .map_err(|err| map_pass_error("sidereon_tle_find_passes", err)));
        write_boxed_handle(out_passes, SidereonPassList { inner });
        SidereonStatus::Ok
    })
}

/// Initialize versioned full-precision pass-finder options with engine defaults
/// (strict UT1 validity).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_pass_options_v1_init(
    out_options: *mut SidereonExactPassOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_exact_pass_options_v1_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        let defaults = PassFinderOptions::default();
        *out_options = SidereonExactPassOptionsV1 {
            abi_version: SIDEREON_EXACT_PASS_OPTIONS_V1_ABI,
            elevation_mask_deg: defaults.elevation_mask_deg,
            step_seconds: defaults.coarse_step_seconds,
            time_tolerance_s: defaults.time_tolerance_seconds,
            permissive_ut1: false,
        };
        SidereonStatus::Ok
    })
}

/// Initialize versioned look-angle validity options with engine defaults
/// (strict UT1 validity).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_look_angle_options_v1_init(
    out_options: *mut SidereonLookAngleOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_look_angle_options_v1_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        *out_options = SidereonLookAngleOptionsV1 {
            abi_version: SIDEREON_LOOK_ANGLE_OPTIONS_V1_ABI,
            permissive_ut1: false,
        };
        SidereonStatus::Ok
    })
}

/// Find full-precision satellite passes over a ground station within
/// `[start_unix_us, end_unix_us)`, preserving split-Julian-date Terrestrial
/// Time instants for interior events and exact UTC instants for window edges.
/// `options` may be NULL for engine defaults. Delegates to
/// `sidereon::passes::find_exact_passes_for_satellite`. Release the returned
/// handle with `sidereon_exact_pass_list_free`.
/// The field `time_tolerance_s` of the options says which dips and short passes a
/// search can miss.
/// A search of more than `1e8` sampling steps is refused.
///
/// Safety: `tle` must be a live handle; `station` must point to a
/// `SidereonGroundStation`; `out_passes` must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_find_exact_passes(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonPassFinderOptions,
    out_passes: *mut *mut SidereonExactPassList,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_find_exact_passes";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_passes = c_try!(require_out(out_passes, OP, "out_passes"));
        *out_passes = ptr::null_mut();
        let tle = c_try!(require_ref(tle, OP, "tle"));
        let station = c_try!(require_ref(station, OP, "station"));
        let core_options = match options.as_ref() {
            Some(opts) => PassFinderOptions::default()
                .with_elevation_mask_deg(opts.elevation_mask_deg)
                .with_coarse_step_seconds(opts.step_seconds)
                .with_time_tolerance_seconds(opts.time_tolerance_s),
            None => PassFinderOptions::default(),
        };
        let inner = c_try!(find_exact_passes_for_satellite(
            &tle.satellite,
            ground_station_from_c(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            core_options,
        )
        .map_err(|err| map_pass_error(OP, err)));
        write_boxed_handle(
            out_passes,
            SidereonExactPassList {
                inner,
                degraded: None,
            },
        );
        SidereonStatus::Ok
    })
}

/// Find full-precision satellite passes over a ground station under an
/// explicit UT1 validity mode. `options` may be NULL for strict defaults.
/// Delegates to `sidereon::passes::find_exact_passes_for_satellite_with_validity`.
/// Query any UT1 departure with `sidereon_exact_pass_list_ut1_degraded`, and
/// release the handle with `sidereon_exact_pass_list_free`.
/// The field `time_tolerance_s` of the options says which dips and short passes a
/// search can miss.
/// A search of more than `1e8` sampling steps is refused.
///
/// Safety: `tle` must be a live handle; `station` must point to a
/// `SidereonGroundStation`; `out_passes` must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_find_exact_passes_with_validity(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    start_unix_us: i64,
    end_unix_us: i64,
    options: *const SidereonExactPassOptionsV1,
    out_passes: *mut *mut SidereonExactPassList,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_find_exact_passes_with_validity";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_passes = c_try!(require_out(out_passes, OP, "out_passes"));
        *out_passes = ptr::null_mut();
        let tle = c_try!(require_ref(tle, OP, "tle"));
        let station = c_try!(require_ref(station, OP, "station"));
        let (core_options, validity) = c_try!(exact_pass_options_v1_from_c(OP, options));
        let validated = c_try!(find_exact_passes_for_satellite_with_validity(
            &tle.satellite,
            ground_station_from_c(station),
            UtcInstant::from_unix_microseconds(start_unix_us),
            UtcInstant::from_unix_microseconds(end_unix_us),
            core_options,
            validity,
        )
        .map_err(|err| map_pass_error(OP, err)));
        write_boxed_handle(
            out_passes,
            SidereonExactPassList {
                inner: validated.value,
                degraded: validated.degraded,
            },
        );
        SidereonStatus::Ok
    })
}

/// Write the number of passes in an exact pass-list handle to `*out_count`.
///
/// Safety: `passes` must be a live handle; `out_count` must point to a `size_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_pass_list_count(
    passes: *const SidereonExactPassList,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_exact_pass_list_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(out_count, OP, "out_count"));
        *out_count = 0;
        let passes = c_try!(require_ref(passes, OP, "passes"));
        *out_count = passes.inner.len();
        SidereonStatus::Ok
    })
}

/// Copy full-precision pass rows from an exact pass-list handle. Uses the
/// variable-length output contract documented at the top of the header.
///
/// Safety: `passes` must be a live handle; `out` must point to at least `len`
/// writable entries or be NULL when `len` is 0; `out_written` and `out_required`
/// must point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_pass_list_values(
    passes: *const SidereonExactPassList,
    out: *mut SidereonExactSatellitePass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_exact_pass_list_values";
    clear_outputs!([out_written, out_required; out => len], [passes]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let passes = c_try!(require_ref(passes, OP, "passes"));
        let values: Vec<SidereonExactSatellitePass> =
            passes.inner.iter().map(exact_satellite_pass_to_c).collect();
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

/// Convert every exact pass in a pass-list handle to its microsecond UTC
/// `SidereonSatellitePass` form via `ExactSatellitePass::to_utc_pass`. Uses
/// the variable-length output contract documented at the top of the header.
///
/// Safety: `passes` must be a live handle; `out` must point to at least `len`
/// writable entries or be NULL when `len` is 0; `out_written` and `out_required`
/// must point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_pass_list_to_utc_passes(
    passes: *const SidereonExactPassList,
    out: *mut SidereonSatellitePass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_exact_pass_list_to_utc_passes";
    clear_outputs!([out_written, out_required; out => len], [passes]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let passes = c_try!(require_ref(passes, OP, "passes"));
        let mut values = Vec::with_capacity(passes.inner.len());
        for pass in &passes.inner {
            let Some(utc_pass) = pass.to_utc_pass() else {
                return map_pass_error(
                    OP,
                    PassError::InvalidInput {
                        field: "pass",
                        reason: "exact pass instant cannot be represented as UtcInstant",
                    },
                );
            };
            values.push(satellite_pass_to_c(&utc_pass));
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

/// Report the UT1 degradation code (`SidereonUt1Degradation`) recorded when
/// the exact pass list was produced.
///
/// Safety: `passes` must be a live handle; `out_degraded` must point to a `uint32_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_pass_list_ut1_degraded(
    passes: *const SidereonExactPassList,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_exact_pass_list_ut1_degraded";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_degraded = c_try!(require_out(out_degraded, OP, "out_degraded"));
        *out_degraded = SidereonUt1Degradation::None as u32;
        let passes = c_try!(require_ref(passes, OP, "passes"));
        *out_degraded = SidereonUt1Degradation::from_core(passes.degraded) as u32;
        SidereonStatus::Ok
    })
}

/// Release a full-precision pass-list handle. Null is a no-op.
///
/// Safety: `passes` must be NULL or a live handle from
/// `sidereon_tle_find_exact_passes` or `sidereon_tle_find_exact_passes_with_validity`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_exact_pass_list_free(passes: *mut SidereonExactPassList) {
    ffi_boundary("sidereon_exact_pass_list_free", (), || {
        free_boxed(passes);
    });
}

/// Find full-precision satellite passes for a fleet of TLE line pairs.
/// `opsmode` is one of `SidereonTleOpsMode_*` encoded as `uint32_t`. When
/// `parallel` is true, delegates to
/// `sidereon::passes::find_exact_passes_batch_parallel_with_validity`;
/// otherwise delegates to `find_exact_passes_batch_serial_with_validity`.
/// `options` may be NULL for strict defaults. Release the returned handle with
/// `sidereon_tle_batch_exact_passes_free`.
/// A satellite whose lines hold no valid TLE, whose elements SGP4 refuses, or that
/// has no SGP4 state anywhere in the window does not stop the others: the
/// functions that read its passes return an error, and
/// `sidereon_tle_batch_exact_passes_error_payload` gives the cause. A line that is
/// empty, longer than 128 bytes or not valid UTF-8 is no valid TLE either. Every
/// other refusal returns an error for the whole call and a NULL handle: a NULL
/// line, a window that ends before it starts, and a search of more than `1e8`
/// sampling steps for one satellite, among others.
///
/// Safety: `tles` must point to `tle_count` line pairs (or be NULL when
/// `tle_count` is 0); `station` must point to a `SidereonGroundStation`;
/// `out_batch` must point to handle storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_tle_batch_find_exact_passes(
    tles: *const SidereonTlePair,
    tle_count: usize,
    station: *const SidereonGroundStation,
    start_unix_us: i64,
    end_unix_us: i64,
    opsmode: u32,
    parallel: bool,
    options: *const SidereonExactPassOptionsV1,
    out_batch: *mut *mut SidereonTleBatchExactPasses,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_find_exact_passes";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_batch = c_try!(require_out(out_batch, OP, "out_batch"));
        *out_batch = ptr::null_mut();
        let mode = c_try!(tle_ops_mode_from_c(OP, opsmode));
        let read = c_try!(tle_pair_elements_from_c(OP, tles, tle_count));
        let station = c_try!(require_ref(station, OP, "station"));
        let (core_options, validity) = c_try!(exact_pass_options_v1_from_c(OP, options));
        // The search of a satellite checks the window, and there may be none.
        if end_unix_us < start_unix_us {
            return map_pass_error(OP, crate::satellite::REVERSED_PASS_WINDOW);
        }
        let ground_station = ground_station_from_c(station);
        let start = UtcInstant::from_unix_microseconds(start_unix_us);
        let end = UtcInstant::from_unix_microseconds(end_unix_us);
        let elements: Vec<_> = read
            .iter()
            .filter_map(|read| read.as_ref().ok().cloned())
            .collect();
        let results = if parallel {
            find_exact_passes_batch_parallel_with_validity(
                &elements,
                ground_station,
                start,
                end,
                core_options,
                mode,
                validity,
            )
        } else {
            find_exact_passes_batch_serial_with_validity(
                &elements,
                ground_station,
                start,
                end,
                core_options,
                mode,
                validity,
            )
        };
        let mut inner = Vec::with_capacity(read.len());
        let mut degraded = Vec::with_capacity(read.len());
        let mut results = results.into_iter();
        for read in read {
            let result = match read {
                Ok(_) => results.next().expect("one result for each element set"),
                Err(refused) => {
                    inner.push(Err(refused));
                    degraded.push(None);
                    continue;
                }
            };
            match result {
                Ok(validated) => {
                    inner.push(Ok(validated.value));
                    degraded.push(validated.degraded);
                }
                Err(error) if refuses_elements(&error) => {
                    inner.push(Err(error.into()));
                    degraded.push(None);
                }
                Err(error) => return map_pass_error(OP, error),
            }
        }
        write_boxed_handle(out_batch, SidereonTleBatchExactPasses { inner, degraded });
        SidereonStatus::Ok
    })
}

/// Write the number of satellites in a batched exact-pass handle to `*out_count`.
///
/// Safety: `batch` must be a live handle; `out_count` must point to a `size_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_exact_passes_satellite_count(
    batch: *const SidereonTleBatchExactPasses,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_exact_passes_satellite_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(out_count, OP, "out_count"));
        *out_count = 0;
        let batch = c_try!(require_ref(batch, OP, "batch"));
        *out_count = batch.inner.len();
        SidereonStatus::Ok
    })
}

/// Write the number of passes for `satellite_index` in a batched exact-pass
/// handle to `*out_count`.
///
/// Safety: `batch` must be a live handle; `out_count` must point to a `size_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_exact_passes_pass_count(
    batch: *const SidereonTleBatchExactPasses,
    satellite_index: usize,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_exact_passes_pass_count";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(out_count, OP, "out_count"));
        *out_count = 0;
        let batch = c_try!(require_ref(batch, OP, "batch"));
        let passes = c_try!(batch.passes_of(OP, satellite_index));
        *out_count = passes.len();
        SidereonStatus::Ok
    })
}

/// Copy full-precision passes for `satellite_index` in a batched exact-pass
/// handle. Uses the variable-length output contract.
///
/// Safety: `batch` must be a live handle; `out` must point to `len` writable
/// entries or be NULL when `len` is 0; `out_written` and `out_required` must
/// point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_exact_passes_values(
    batch: *const SidereonTleBatchExactPasses,
    satellite_index: usize,
    out: *mut SidereonExactSatellitePass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_exact_passes_values";
    clear_outputs!([out_written, out_required; out => len], [batch]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let batch = c_try!(require_ref(batch, OP, "batch"));
        let passes = c_try!(batch.passes_of(OP, satellite_index));
        let values: Vec<SidereonExactSatellitePass> =
            passes.iter().map(exact_satellite_pass_to_c).collect();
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

/// Convert the exact passes for `satellite_index` in a batched exact-pass
/// handle into microsecond UTC `SidereonSatellitePass` rows via
/// `ExactSatellitePass::to_utc_pass`. Uses the variable-length output contract.
///
/// Safety: `batch` must be a live handle; `out` must point to `len` writable
/// entries or be NULL when `len` is 0; `out_written` and `out_required` must
/// point to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_exact_passes_to_utc_passes(
    batch: *const SidereonTleBatchExactPasses,
    satellite_index: usize,
    out: *mut SidereonSatellitePass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_exact_passes_to_utc_passes";
    clear_outputs!([out_written, out_required; out => len], [batch]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let batch = c_try!(require_ref(batch, OP, "batch"));
        let passes = c_try!(batch.passes_of(OP, satellite_index));
        let mut values = Vec::with_capacity(passes.len());
        for pass in passes {
            let Some(utc_pass) = pass.to_utc_pass() else {
                return map_pass_error(
                    OP,
                    PassError::InvalidInput {
                        field: "pass",
                        reason: "exact pass instant cannot be represented as UtcInstant",
                    },
                );
            };
            values.push(satellite_pass_to_c(&utc_pass));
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

/// Report the UT1 degradation code (`SidereonUt1Degradation`) for
/// `satellite_index` in a batched exact-pass handle.
///
/// Safety: `batch` must be a live handle; `out_degraded` must point to a `uint32_t`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_exact_passes_ut1_degraded(
    batch: *const SidereonTleBatchExactPasses,
    satellite_index: usize,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_exact_passes_ut1_degraded";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_degraded = c_try!(require_out(out_degraded, OP, "out_degraded"));
        *out_degraded = SidereonUt1Degradation::None as u32;
        let batch = c_try!(require_ref(batch, OP, "batch"));
        c_try!(batch.passes_of(OP, satellite_index));
        *out_degraded = SidereonUt1Degradation::from_core(batch.degraded[satellite_index]) as u32;
        SidereonStatus::Ok
    })
}

/// Copy the typed error payload of a satellite without a result in a batched
/// exact-pass handle, as JSON without a terminator. Uses the variable-length
/// output contract. `field` names the refused element, such as
/// `element.eccentricity`, or is `elements` when no single one is at fault, also
/// for lines that are no TLE or no text; `reason` says what is wrong, and
/// `sgp4_code` is the error code of SGP4 or null. A satellite with a result has no
/// payload and gives `SIDEREON_STATUS_INVALID_ARGUMENT`.
///
/// Safety: `batch` must be a live handle; when `len` is nonzero, `out_payload`
/// must point to `len` writable bytes; `out_written` and `out_required` must point
/// to `size_t` values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_exact_passes_error_payload(
    batch: *const SidereonTleBatchExactPasses,
    satellite_index: usize,
    out_payload: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_exact_passes_error_payload";
    clear_outputs!([out_written, out_required; out_payload => len], [batch]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let batch = c_try!(require_ref(batch, OP, "batch"));
        let errors: Vec<Option<serde_json::Value>> = batch
            .inner
            .iter()
            .map(|result| result.as_ref().err().map(|refused| refused.payload.clone()))
            .collect();
        crate::satellite::copy_constellation_error_payload(
            &errors,
            satellite_index,
            OP,
            out_payload,
            len,
            out_written,
            out_required,
        )
    })
}

/// Release a batched full-precision pass handle. Null is a no-op.
///
/// Safety: `batch` must be NULL or a live handle from
/// `sidereon_tle_batch_find_exact_passes`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_exact_passes_free(
    batch: *mut SidereonTleBatchExactPasses,
) {
    ffi_boundary("sidereon_tle_batch_exact_passes_free", (), || {
        free_boxed(batch);
    });
}

/// Compute a single topocentric look angle from a TLE at one full-precision
/// scale-tagged instant under strict UT1 validity. Delegates to
/// `sidereon::passes::look_angle_arc_at_instants` (preserving the TLE handle's
/// loaded SGP4 opsmode, matching `look_angle_at_instant` bit for bit).
///
/// Safety: `tle` must be a live handle; `station`, `instant`, and `out` must
/// point to valid storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_look_angle_at_instant(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    instant: *const SidereonClockEpoch,
    out: *mut SidereonLookAngle,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_look_angle_at_instant";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonLookAngle {
            azimuth_deg: 0.0,
            elevation_deg: 0.0,
            range_km: 0.0,
        };
        let tle = c_try!(require_ref(tle, OP, "tle"));
        let station = c_try!(require_ref(station, OP, "station"));
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        let looks = c_try!(look_angle_arc_at_instants(
            &tle.satellite,
            ground_station_from_c(station),
            &[core_instant],
        )
        .map_err(|err| map_look_angle_error(OP, err)));
        *out = look_angle_to_c(&looks[0]);
        SidereonStatus::Ok
    })
}

/// Compute a single topocentric look angle from a TLE at one full-precision
/// scale-tagged instant under an explicit UT1 validity mode. `options` may be
/// NULL for strict UT1 validity; `out_degraded` may be NULL. Delegates to
/// `sidereon::passes::look_angle_arc_at_instants_with_validity`.
///
/// Safety: `tle` must be a live handle; `station`, `instant`, and `out` must
/// point to valid storage; `out_degraded` may be NULL or disjoint writable
/// `uint32_t` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_look_angle_at_instant_with_validity(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    instant: *const SidereonClockEpoch,
    options: *const SidereonLookAngleOptionsV1,
    out: *mut SidereonLookAngle,
    out_degraded: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_look_angle_at_instant_with_validity";
    clear_outputs!([out, out_degraded], [tle, station, instant, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out.is_null() && !out_degraded.is_null() {
            let out_range = c_try!(checked_output_range(OP, out, 1, "out"));
            let deg_range = c_try!(checked_output_range(OP, out_degraded, 1, "out_degraded"));
            c_try!(reject_overlapping_outputs(
                OP,
                out_range,
                deg_range,
                "out",
                "out_degraded"
            ));
        }
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonLookAngle {
            azimuth_deg: 0.0,
            elevation_deg: 0.0,
            range_km: 0.0,
        };
        if !out_degraded.is_null() {
            *out_degraded = SidereonUt1Degradation::None as u32;
        }
        let tle = c_try!(require_ref(tle, OP, "tle"));
        let station = c_try!(require_ref(station, OP, "station"));
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let validity = c_try!(look_angle_options_v1_from_c(OP, options));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        let validated = c_try!(look_angle_arc_at_instants_with_validity(
            &tle.satellite,
            ground_station_from_c(station),
            &[core_instant],
            validity,
        )
        .map_err(|err| map_look_angle_error(OP, err)));
        *out = look_angle_to_c(&validated.value[0]);
        if !out_degraded.is_null() {
            *out_degraded = SidereonUt1Degradation::from_core(validated.degraded) as u32;
        }
        SidereonStatus::Ok
    })
}

/// Compute topocentric look angles from a TLE over full-precision scale-tagged
/// instants under strict UT1 validity. Delegates to
/// `sidereon::passes::look_angle_arc_at_instants`. Release the returned handle
/// with `sidereon_look_angles_free`.
///
/// Safety: `tle` must be a live handle; `station` must point to a
/// `SidereonGroundStation`; `instants` must point to `instant_count` entries
/// (or be NULL when `instant_count` is 0); `out_look_angles` must point to
/// handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_look_angles_at_instants(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    instants: *const SidereonClockEpoch,
    instant_count: usize,
    out_look_angles: *mut *mut SidereonLookAngles,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_look_angles_at_instants";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_look_angles = c_try!(require_out(out_look_angles, OP, "out_look_angles"));
        *out_look_angles = ptr::null_mut();
        let tle = c_try!(require_ref(tle, OP, "tle"));
        let station = c_try!(require_ref(station, OP, "station"));
        let core_instants = c_try!(clock_epochs_from_c(OP, instants, instant_count));
        let inner = c_try!(look_angle_arc_at_instants(
            &tle.satellite,
            ground_station_from_c(station),
            &core_instants,
        )
        .map_err(|err| map_look_angle_error(OP, err)));
        write_boxed_handle(out_look_angles, SidereonLookAngles { inner });
        SidereonStatus::Ok
    })
}

/// Compute topocentric look angles from a TLE over full-precision scale-tagged
/// instants under an explicit UT1 validity mode. `options` may be NULL for
/// strict UT1 validity; `out_degraded` may be NULL. Delegates to
/// `sidereon::passes::look_angle_arc_at_instants_with_validity`. Release the
/// returned handle with `sidereon_look_angles_free`.
///
/// Safety: `tle` must be a live handle; `station` must point to a
/// `SidereonGroundStation`; `instants` must point to `instant_count` entries
/// (or be NULL when `instant_count` is 0); `out_look_angles` and optional
/// `out_degraded` must point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_look_angles_at_instants_with_validity(
    tle: *const SidereonTle,
    station: *const SidereonGroundStation,
    instants: *const SidereonClockEpoch,
    instant_count: usize,
    options: *const SidereonLookAngleOptionsV1,
    out_degraded: *mut u32,
    out_look_angles: *mut *mut SidereonLookAngles,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_look_angles_at_instants_with_validity";
    clear_outputs!(
        [out_degraded, out_look_angles],
        [tle, station, instants => instant_count, options]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out_look_angles.is_null() && !out_degraded.is_null() {
            let out_range = c_try!(checked_output_range(
                OP,
                out_look_angles,
                1,
                "out_look_angles"
            ));
            let deg_range = c_try!(checked_output_range(OP, out_degraded, 1, "out_degraded"));
            c_try!(reject_overlapping_outputs(
                OP,
                out_range,
                deg_range,
                "out_look_angles",
                "out_degraded"
            ));
        }
        let out_look_angles = c_try!(require_out(out_look_angles, OP, "out_look_angles"));
        *out_look_angles = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = SidereonUt1Degradation::None as u32;
        }
        let tle = c_try!(require_ref(tle, OP, "tle"));
        let station = c_try!(require_ref(station, OP, "station"));
        let validity = c_try!(look_angle_options_v1_from_c(OP, options));
        let core_instants = c_try!(clock_epochs_from_c(OP, instants, instant_count));
        let validated = c_try!(look_angle_arc_at_instants_with_validity(
            &tle.satellite,
            ground_station_from_c(station),
            &core_instants,
            validity,
        )
        .map_err(|err| map_look_angle_error(OP, err)));
        if !out_degraded.is_null() {
            *out_degraded = SidereonUt1Degradation::from_core(validated.degraded) as u32;
        }
        write_boxed_handle(
            out_look_angles,
            SidereonLookAngles {
                inner: validated.value,
            },
        );
        SidereonStatus::Ok
    })
}

#[allow(clippy::too_many_arguments)]
unsafe fn tle_batch_look_angles_at_instants_impl(
    fn_name: &str,
    tles: *const SidereonTlePair,
    tle_count: usize,
    station: *const SidereonGroundStation,
    instants: *const SidereonClockEpoch,
    instant_count: usize,
    opsmode: u32,
    parallel: bool,
    options: *const SidereonLookAngleOptionsV1,
    out_degraded: *mut u32,
    out_batch: *mut *mut SidereonTleBatchLookAngles,
) -> SidereonStatus {
    engine_error_operation_boundary(fn_name, SidereonStatus::Panic, || {
        if !out_batch.is_null() && !out_degraded.is_null() {
            let out_range = c_try!(checked_output_range(fn_name, out_batch, 1, "out_batch"));
            let deg_range = c_try!(checked_output_range(
                fn_name,
                out_degraded,
                1,
                "out_degraded"
            ));
            c_try!(reject_overlapping_outputs(
                fn_name,
                out_range,
                deg_range,
                "out_batch",
                "out_degraded"
            ));
        }
        let out_batch = c_try!(require_out(out_batch, fn_name, "out_batch"));
        *out_batch = ptr::null_mut();
        if !out_degraded.is_null() {
            *out_degraded = SidereonUt1Degradation::None as u32;
        }
        let satellites = c_try!(tle_pair_satellites_from_c(
            fn_name, tles, tle_count, opsmode
        ));
        let station = c_try!(require_ref(station, fn_name, "station"));
        let validity = c_try!(look_angle_options_v1_from_c(fn_name, options));
        let core_instants = c_try!(clock_epochs_from_c(fn_name, instants, instant_count));
        let epoch_count = core_instants.len();
        let ground_station = ground_station_from_c(station);
        let results = if parallel {
            look_angle_batch_at_instants_parallel_with_validity(
                &satellites,
                ground_station,
                &core_instants,
                validity,
            )
        } else {
            look_angle_batch_at_instants_serial_with_validity(
                &satellites,
                ground_station,
                &core_instants,
                validity,
            )
        };
        let mut inner = Vec::with_capacity(results.len());
        let mut first_degraded = None;
        for result in results {
            let validated = c_try!(result.map_err(|err| map_look_angle_error(fn_name, err)));
            if first_degraded.is_none() {
                first_degraded = validated.degraded;
            }
            inner.push(validated.value);
        }
        if !out_degraded.is_null() {
            *out_degraded = SidereonUt1Degradation::from_core(first_degraded) as u32;
        }
        write_boxed_handle(out_batch, SidereonTleBatchLookAngles { epoch_count, inner });
        SidereonStatus::Ok
    })
}

/// Compute topocentric look angles for a fleet of TLEs over a shared grid of
/// full-precision scale-tagged instants under strict UT1 validity. Delegates
/// to `look_angle_batch_at_instants_serial` or `_parallel`. Release the handle
/// with `sidereon_tle_batch_look_angles_free`.
///
/// Safety: `tles` must point to `tle_count` line pairs; `station` must point
/// to a `SidereonGroundStation`; `instants` must point to `instant_count`
/// entries; `out_batch` must point to handle storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_tle_batch_look_angles_at_instants(
    tles: *const SidereonTlePair,
    tle_count: usize,
    station: *const SidereonGroundStation,
    instants: *const SidereonClockEpoch,
    instant_count: usize,
    opsmode: u32,
    parallel: bool,
    out_batch: *mut *mut SidereonTleBatchLookAngles,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_look_angles_at_instants";
    tle_batch_look_angles_at_instants_impl(
        OP,
        tles,
        tle_count,
        station,
        instants,
        instant_count,
        opsmode,
        parallel,
        ptr::null(),
        ptr::null_mut(),
        out_batch,
    )
}

/// Compute topocentric look angles for a fleet of TLEs over a shared grid of
/// full-precision scale-tagged instants under an explicit UT1 validity mode.
/// `options` may be NULL for strict UT1 validity; `out_degraded` may be NULL.
/// Delegates to `look_angle_batch_at_instants_serial_with_validity` or
/// `look_angle_batch_at_instants_parallel_with_validity`. Release the handle
/// with `sidereon_tle_batch_look_angles_free`.
///
/// Safety: `tles` must point to `tle_count` line pairs; `station` must point
/// to a `SidereonGroundStation`; `instants` must point to `instant_count`
/// entries; `out_batch` and optional `out_degraded` must point to disjoint
/// writable storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_tle_batch_look_angles_at_instants_with_validity(
    tles: *const SidereonTlePair,
    tle_count: usize,
    station: *const SidereonGroundStation,
    instants: *const SidereonClockEpoch,
    instant_count: usize,
    opsmode: u32,
    parallel: bool,
    options: *const SidereonLookAngleOptionsV1,
    out_degraded: *mut u32,
    out_batch: *mut *mut SidereonTleBatchLookAngles,
) -> SidereonStatus {
    const OP: &str = "sidereon_tle_batch_look_angles_at_instants_with_validity";
    clear_outputs!(
        [out_degraded, out_batch],
        [tles => tle_count, station, instants => instant_count, options]
    );
    tle_batch_look_angles_at_instants_impl(
        OP,
        tles,
        tle_count,
        station,
        instants,
        instant_count,
        opsmode,
        parallel,
        options,
        out_degraded,
        out_batch,
    )
}

/// Convert a full-precision pass event instant (`SidereonClockEpoch`) into a
/// UTC `SidereonRtklibEpoch`, preserving its binary64 second fraction without
/// nanosecond truncation. Delegates to `sidereon::passes::pass_instant_to_utc_epoch`.
///
/// Safety: `instant` must point to a `SidereonClockEpoch`; `out_epoch` must
/// point to writable `SidereonRtklibEpoch` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_pass_instant_to_utc_epoch(
    instant: *const SidereonClockEpoch,
    out_epoch: *mut SidereonRtklibEpoch,
) -> SidereonStatus {
    const OP: &str = "sidereon_pass_instant_to_utc_epoch";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_epoch = c_try!(require_out(out_epoch, OP, "out_epoch"));
        *out_epoch = SidereonRtklibEpoch::default();
        let instant = c_try!(require_ref(instant, OP, "instant"));
        let core_instant = c_try!(crate::rinex_clock::clock_epoch_from_c(
            OP, "instant", instant
        ));
        let Some(epoch) = core_pass_instant_to_utc_epoch(core_instant) else {
            return map_pass_error(
                OP,
                PassError::InvalidInput {
                    field: "instant",
                    reason: "cannot convert pass instant to UTC RtklibEpoch",
                },
            );
        };
        *out_epoch = rtklib_epoch_to_c(epoch);
        SidereonStatus::Ok
    })
}

/// Write the number of passes in a pass-list handle to *out_count.
///
/// Safety: passes must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_pass_list_count(
    passes: *const SidereonPassList,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary("sidereon_pass_list_count", SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(
            out_count,
            "sidereon_pass_list_count",
            "out_count"
        ));
        *out_count = 0;
        let passes = c_try!(require_ref(passes, "sidereon_pass_list_count", "passes"));
        *out_count = passes.inner.len();
        SidereonStatus::Ok
    })
}

/// Copy pass rows. Uses the variable-length output contract documented at the
/// top of the header.
///
/// Safety: passes must be a live handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_pass_list_values(
    passes: *const SidereonPassList,
    out: *mut SidereonSatellitePass,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [passes]);
    ffi_boundary("sidereon_pass_list_values", SidereonStatus::Panic, || {
        c_try!(init_copy_counts(
            "sidereon_pass_list_values",
            out_written,
            out_required
        ));
        let passes = c_try!(require_ref(passes, "sidereon_pass_list_values", "passes"));
        let values: Vec<SidereonSatellitePass> =
            passes.inner.iter().map(satellite_pass_to_c).collect();
        c_try!(copy_prefix_to_c(
            "sidereon_pass_list_values",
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

/// Compute the per-epoch sub-satellite (ground-track) geodetic points for a TLE
/// over UTC unix-microsecond epochs. On success writes a newly owned arc handle
/// to *out_track. Release it with sidereon_ground_track_free.
///
/// Safety: tle must be a live handle; epochs_unix_us must point to epoch_count
/// int64_t values; out_track must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_ground_track(
    tle: *const SidereonTle,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    out_track: *mut *mut SidereonGroundTrack,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_tle_ground_track", SidereonStatus::Panic, || {
        let out_track = c_try!(require_out(
            out_track,
            "sidereon_tle_ground_track",
            "out_track"
        ));
        *out_track = ptr::null_mut();
        let tle = c_try!(require_ref(tle, "sidereon_tle_ground_track", "tle"));
        let instants = c_try!(unix_instants_from_c(
            "sidereon_tle_ground_track",
            epochs_unix_us,
            epoch_count,
        ));
        let inner = c_try!(ground_track(&tle.satellite, &instants)
            .map_err(|err| map_look_angle_error("sidereon_tle_ground_track", err)));
        write_boxed_handle(out_track, SidereonGroundTrack { inner });
        SidereonStatus::Ok
    })
}

/// Write the number of points in a ground-track arc to *out_count.
///
/// Safety: track must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ground_track_count(
    track: *const SidereonGroundTrack,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary("sidereon_ground_track_count", SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(
            out_count,
            "sidereon_ground_track_count",
            "out_count"
        ));
        *out_count = 0;
        let track = c_try!(require_ref(track, "sidereon_ground_track_count", "track"));
        *out_count = track.inner.len();
        SidereonStatus::Ok
    })
}

/// Copy ground-track sub-satellite geodetic points. Uses the variable-length
/// output contract documented at the top of the header.
///
/// Safety: track must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ground_track_values(
    track: *const SidereonGroundTrack,
    out: *mut SidereonGeodetic,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [track]);
    ffi_boundary(
        "sidereon_ground_track_values",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ground_track_values",
                out_written,
                out_required
            ));
            let track = c_try!(require_ref(track, "sidereon_ground_track_values", "track"));
            let values: Vec<SidereonGeodetic> = track.inner.iter().map(geodetic_to_c).collect();
            c_try!(copy_prefix_to_c(
                "sidereon_ground_track_values",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Write the number of visible satellites in a visibility snapshot to
/// *out_count.
///
/// Safety: visible must be a live handle; out_count must point to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visible_list_count(
    visible: *const SidereonVisibleList,
    out_count: *mut usize,
) -> SidereonStatus {
    ffi_boundary("sidereon_visible_list_count", SidereonStatus::Panic, || {
        let out_count = c_try!(require_out(
            out_count,
            "sidereon_visible_list_count",
            "out_count"
        ));
        *out_count = 0;
        let visible = c_try!(require_ref(
            visible,
            "sidereon_visible_list_count",
            "visible"
        ));
        *out_count = visible.inner.len();
        SidereonStatus::Ok
    })
}

/// Copy visible-satellite rows. Uses the variable-length output contract
/// documented at the top of the header.
///
/// Safety: visible must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visible_list_values(
    visible: *const SidereonVisibleList,
    out: *mut SidereonVisibleSatellite,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [visible]);
    ffi_boundary(
        "sidereon_visible_list_values",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_visible_list_values",
                out_written,
                out_required
            ));
            let visible = c_try!(require_ref(
                visible,
                "sidereon_visible_list_values",
                "visible"
            ));
            let values: Vec<SidereonVisibleSatellite> =
                visible.inner.iter().map(visible_satellite_to_c).collect();
            c_try!(copy_prefix_to_c(
                "sidereon_visible_list_values",
                "out",
                &values,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Propagate a fleet of TLEs over a shared UTC unix-microsecond epoch grid.
/// opsmode is one of SidereonTleOpsMode_* encoded as uint32_t. When parallel is
/// true the engine's rayon batch path is used. On success writes a newly owned
/// batch handle to *out_batch. Release it with
/// sidereon_tle_batch_propagation_free.
///
/// Safety: tles must point to tle_count line pairs; epochs_unix_us must point
/// to epoch_count int64_t values; out_batch must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_propagate_tle_batch(
    tles: *const SidereonTlePair,
    tle_count: usize,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    opsmode: u32,
    parallel: bool,
    out_batch: *mut *mut SidereonTleBatchPropagation,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_propagate_tle_batch",
        SidereonStatus::Panic,
        || {
            let out_batch = c_try!(require_out(
                out_batch,
                "sidereon_propagate_tle_batch",
                "out_batch"
            ));
            *out_batch = ptr::null_mut();
            let satellites = c_try!(tle_pair_satellites_from_c(
                "sidereon_propagate_tle_batch",
                tles,
                tle_count,
                opsmode,
            ));
            let instants = c_try!(unix_instants_from_c(
                "sidereon_propagate_tle_batch",
                epochs_unix_us,
                epoch_count,
            ));
            let epoch_count = instants.len();
            let results = if parallel {
                propagate_teme_batch_parallel(&satellites, &instants)
            } else {
                propagate_teme_batch_serial(&satellites, &instants)
            };
            let inner = c_try!(unwrap_prediction_batch(
                "sidereon_propagate_tle_batch",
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

/// Copy the shape of a batched propagation as satellite_count and epoch_count.
///
/// Safety: batch must be a live handle; out_satellite_count and out_epoch_count
/// must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_propagation_shape(
    batch: *const SidereonTleBatchPropagation,
    out_satellite_count: *mut usize,
    out_epoch_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_satellite_count, out_epoch_count], [batch]);
    ffi_boundary(
        "sidereon_tle_batch_propagation_shape",
        SidereonStatus::Panic,
        || {
            let out_satellite_count = c_try!(require_out(
                out_satellite_count,
                "sidereon_tle_batch_propagation_shape",
                "out_satellite_count"
            ));
            *out_satellite_count = 0;
            let out_epoch_count = c_try!(require_out(
                out_epoch_count,
                "sidereon_tle_batch_propagation_shape",
                "out_epoch_count"
            ));
            *out_epoch_count = 0;
            let batch = c_try!(require_ref(
                batch,
                "sidereon_tle_batch_propagation_shape",
                "batch"
            ));
            *out_satellite_count = batch.inner.len();
            *out_epoch_count = batch.epoch_count;
            SidereonStatus::Ok
        },
    )
}

/// Copy flattened satellite-major TEME states from a batched propagation. Uses
/// the variable-length output contract documented at the top of the header.
///
/// Safety: batch must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_propagation_states(
    batch: *const SidereonTleBatchPropagation,
    out: *mut SidereonTemeState,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [batch]);
    ffi_boundary(
        "sidereon_tle_batch_propagation_states",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_tle_batch_propagation_states",
                out_written,
                out_required
            ));
            let batch = c_try!(require_ref(
                batch,
                "sidereon_tle_batch_propagation_states",
                "batch"
            ));
            c_try!(copy_flattened_rows_to_c(
                "sidereon_tle_batch_propagation_states",
                &batch.inner,
                prediction_to_c,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Compute topocentric look angles for a fleet of TLEs over a shared epoch
/// grid. When parallel is true the engine's rayon batch path is used. On
/// success writes a newly owned batch handle to *out_batch. Release it with
/// sidereon_tle_batch_look_angles_free.
///
/// Safety: tles must point to tle_count line pairs; station must point to a
/// SidereonGroundStation; epochs_unix_us must point to epoch_count int64_t
/// values; out_batch must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_look_angles(
    tles: *const SidereonTlePair,
    tle_count: usize,
    station: *const SidereonGroundStation,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    opsmode: u32,
    parallel: bool,
    out_batch: *mut *mut SidereonTleBatchLookAngles,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_tle_batch_look_angles",
        SidereonStatus::Panic,
        || {
            let out_batch = c_try!(require_out(
                out_batch,
                "sidereon_tle_batch_look_angles",
                "out_batch"
            ));
            *out_batch = ptr::null_mut();
            let satellites = c_try!(tle_pair_satellites_from_c(
                "sidereon_tle_batch_look_angles",
                tles,
                tle_count,
                opsmode,
            ));
            let station = c_try!(require_ref(
                station,
                "sidereon_tle_batch_look_angles",
                "station"
            ));
            let instants = c_try!(unix_instants_from_c(
                "sidereon_tle_batch_look_angles",
                epochs_unix_us,
                epoch_count,
            ));
            let epoch_count = instants.len();
            let ground_station = ground_station_from_c(station);
            let results = if parallel {
                look_angle_batch_parallel(&satellites, ground_station, &instants)
            } else {
                look_angle_batch_serial(&satellites, ground_station, &instants)
            };
            let inner = c_try!(unwrap_look_batch("sidereon_tle_batch_look_angles", results));
            write_boxed_handle(out_batch, SidereonTleBatchLookAngles { epoch_count, inner });
            SidereonStatus::Ok
        },
    )
}

/// Copy the shape of a batched look-angle result as satellite_count and
/// epoch_count.
///
/// Safety: batch must be a live handle; out_satellite_count and out_epoch_count
/// must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_look_angles_shape(
    batch: *const SidereonTleBatchLookAngles,
    out_satellite_count: *mut usize,
    out_epoch_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_satellite_count, out_epoch_count], [batch]);
    ffi_boundary(
        "sidereon_tle_batch_look_angles_shape",
        SidereonStatus::Panic,
        || {
            let out_satellite_count = c_try!(require_out(
                out_satellite_count,
                "sidereon_tle_batch_look_angles_shape",
                "out_satellite_count"
            ));
            *out_satellite_count = 0;
            let out_epoch_count = c_try!(require_out(
                out_epoch_count,
                "sidereon_tle_batch_look_angles_shape",
                "out_epoch_count"
            ));
            *out_epoch_count = 0;
            let batch = c_try!(require_ref(
                batch,
                "sidereon_tle_batch_look_angles_shape",
                "batch"
            ));
            *out_satellite_count = batch.inner.len();
            *out_epoch_count = batch.epoch_count;
            SidereonStatus::Ok
        },
    )
}

/// Copy flattened satellite-major look-angle rows from a batched result. Uses
/// the variable-length output contract documented at the top of the header.
///
/// Safety: batch must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_look_angles_values(
    batch: *const SidereonTleBatchLookAngles,
    out: *mut SidereonLookAngle,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [batch]);
    ffi_boundary(
        "sidereon_tle_batch_look_angles_values",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_tle_batch_look_angles_values",
                out_written,
                out_required
            ));
            let batch = c_try!(require_ref(
                batch,
                "sidereon_tle_batch_look_angles_values",
                "batch"
            ));
            c_try!(copy_flattened_rows_to_c(
                "sidereon_tle_batch_look_angles_values",
                &batch.inner,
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

/// Compute sub-satellite (ground-track) geodetic points for a fleet of TLEs
/// over a shared UTC unix-microsecond epoch grid. opsmode is one of
/// SidereonTleOpsMode_* encoded as uint32_t. When parallel is true the
/// engine's rayon batch path is used. On success writes a newly owned batch
/// handle to *out_batch. Release it with
/// sidereon_tle_batch_ground_tracks_free.
///
/// Safety: tles must point to tle_count line pairs; epochs_unix_us must point
/// to epoch_count int64_t values; out_batch must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_ground_tracks(
    tles: *const SidereonTlePair,
    tle_count: usize,
    epochs_unix_us: *const i64,
    epoch_count: usize,
    opsmode: u32,
    parallel: bool,
    out_batch: *mut *mut SidereonTleBatchGroundTracks,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_tle_batch_ground_tracks",
        SidereonStatus::Panic,
        || {
            let out_batch = c_try!(require_out(
                out_batch,
                "sidereon_tle_batch_ground_tracks",
                "out_batch"
            ));
            *out_batch = ptr::null_mut();
            let satellites = c_try!(tle_pair_satellites_from_c(
                "sidereon_tle_batch_ground_tracks",
                tles,
                tle_count,
                opsmode,
            ));
            let instants = c_try!(unix_instants_from_c(
                "sidereon_tle_batch_ground_tracks",
                epochs_unix_us,
                epoch_count,
            ));
            let epoch_count = instants.len();
            let results = if parallel {
                ground_track_batch_parallel(&satellites, &instants)
            } else {
                ground_track_batch_serial(&satellites, &instants)
            };
            let inner = c_try!(unwrap_look_batch(
                "sidereon_tle_batch_ground_tracks",
                results
            ));
            write_boxed_handle(
                out_batch,
                SidereonTleBatchGroundTracks { epoch_count, inner },
            );
            SidereonStatus::Ok
        },
    )
}

/// Copy the shape of a batched ground-track result as satellite_count and
/// epoch_count.
///
/// Safety: batch must be a live handle; out_satellite_count and out_epoch_count
/// must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_ground_tracks_shape(
    batch: *const SidereonTleBatchGroundTracks,
    out_satellite_count: *mut usize,
    out_epoch_count: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_satellite_count, out_epoch_count], [batch]);
    ffi_boundary(
        "sidereon_tle_batch_ground_tracks_shape",
        SidereonStatus::Panic,
        || {
            let out_satellite_count = c_try!(require_out(
                out_satellite_count,
                "sidereon_tle_batch_ground_tracks_shape",
                "out_satellite_count"
            ));
            *out_satellite_count = 0;
            let out_epoch_count = c_try!(require_out(
                out_epoch_count,
                "sidereon_tle_batch_ground_tracks_shape",
                "out_epoch_count"
            ));
            *out_epoch_count = 0;
            let batch = c_try!(require_ref(
                batch,
                "sidereon_tle_batch_ground_tracks_shape",
                "batch"
            ));
            *out_satellite_count = batch.inner.len();
            *out_epoch_count = batch.epoch_count;
            SidereonStatus::Ok
        },
    )
}

/// Copy flattened satellite-major ground-track geodetic rows from a batched
/// result. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: batch must be a live handle; out must point to at least len writable
/// entries or be NULL when len is 0; out_written and out_required must point to
/// size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_ground_tracks_values(
    batch: *const SidereonTleBatchGroundTracks,
    out: *mut SidereonGeodetic,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [batch]);
    ffi_boundary(
        "sidereon_tle_batch_ground_tracks_values",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_tle_batch_ground_tracks_values",
                out_written,
                out_required
            ));
            let batch = c_try!(require_ref(
                batch,
                "sidereon_tle_batch_ground_tracks_values",
                "batch"
            ));
            c_try!(copy_flattened_rows_to_c(
                "sidereon_tle_batch_ground_tracks_values",
                &batch.inner,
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

/// Release a TLE handle. Null is a no-op. A non-null handle must come from
/// sidereon_tle_load and must be freed exactly once with this function.
///
/// Safety: tle must be NULL or a live handle from sidereon_tle_load. Passing a
/// handle after it has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_free(tle: *mut SidereonTle) {
    ffi_boundary("sidereon_tle_free", (), || {
        free_boxed(tle);
    });
}

/// Create an empty SGP4 decay latch.
///
/// Safety: out_latch must point to storage for a SidereonSgp4DecayLatch*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_decay_latch_new(
    out_latch: *mut *mut SidereonSgp4DecayLatch,
) -> SidereonStatus {
    clear_outputs!([out_latch], []);
    ffi_boundary(
        "sidereon_sgp4_decay_latch_new",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_latch,
                "sidereon_sgp4_decay_latch_new",
                "out_latch"
            ));
            *out = ptr::null_mut();
            write_boxed_handle(
                out,
                SidereonSgp4DecayLatch {
                    inner: DecayLatch::new(),
                },
            );
            SidereonStatus::Ok
        },
    )
}

/// Clear the recorded decay state from a latch.
///
/// Safety: latch must be a live SidereonSgp4DecayLatch handle.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_decay_latch_clear(
    latch: *mut SidereonSgp4DecayLatch,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sgp4_decay_latch_clear",
        SidereonStatus::Panic,
        || {
            let latch = c_try!(require_mut(
                latch,
                "sidereon_sgp4_decay_latch_clear",
                "latch"
            ));
            latch.inner.clear();
            SidereonStatus::Ok
        },
    )
}

/// Copy the first failing epoch recorded by a decay latch.
///
/// Safety: latch must be live; out_has_epoch and out_minutes_since_epoch must
/// point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_decay_latch_first_failing_epoch(
    latch: *const SidereonSgp4DecayLatch,
    out_has_epoch: *mut bool,
    out_minutes_since_epoch: *mut f64,
) -> SidereonStatus {
    clear_outputs!([out_has_epoch, out_minutes_since_epoch], [latch]);
    ffi_boundary(
        "sidereon_sgp4_decay_latch_first_failing_epoch",
        SidereonStatus::Panic,
        || {
            let out_has = c_try!(require_out(
                out_has_epoch,
                "sidereon_sgp4_decay_latch_first_failing_epoch",
                "out_has_epoch"
            ));
            *out_has = false;
            let out_minutes = c_try!(require_out(
                out_minutes_since_epoch,
                "sidereon_sgp4_decay_latch_first_failing_epoch",
                "out_minutes_since_epoch"
            ));
            *out_minutes = 0.0;
            let latch = c_try!(require_ref(
                latch,
                "sidereon_sgp4_decay_latch_first_failing_epoch",
                "latch"
            ));
            if let Some(epoch) = latch.inner.first_failing_epoch() {
                *out_has = true;
                *out_minutes = epoch.0;
            }
            SidereonStatus::Ok
        },
    )
}

/// Release an SGP4 decay latch handle. Passing NULL is a no-op.
///
/// Safety: latch must be NULL or a live handle from
/// sidereon_sgp4_decay_latch_new.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sgp4_decay_latch_free(latch: *mut SidereonSgp4DecayLatch) {
    ffi_boundary("sidereon_sgp4_decay_latch_free", (), || {
        free_boxed(latch);
    });
}

/// Release a parsed TLE file handle. Null is a no-op. A non-null handle must
/// come from sidereon_parse_tle_file and must be freed exactly once with this
/// function. TLE handles previously obtained with sidereon_tle_file_satellite
/// are independent and are unaffected by freeing the file.
///
/// Safety: file must be NULL or a live handle from sidereon_parse_tle_file.
/// Passing a handle after it has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_file_free(file: *mut SidereonTleFile) {
    ffi_boundary("sidereon_tle_file_free", (), || {
        free_boxed(file);
    });
}

/// Release a TLE propagation handle. Null is a no-op. A non-null handle must
/// come from sidereon_tle_propagate and must be freed exactly once with this
/// function.
///
/// Safety: propagation must be NULL or a live handle from
/// sidereon_tle_propagate. Passing a handle after it has already been freed is
/// invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_propagation_free(propagation: *mut SidereonTlePropagation) {
    ffi_boundary("sidereon_tle_propagation_free", (), || {
        free_boxed(propagation);
    });
}

/// Release a look-angle handle. Null is a no-op. A non-null handle must come
/// from sidereon_tle_look_angles and must be freed exactly once with this
/// function.
///
/// Safety: look_angles must be NULL or a live handle from
/// sidereon_tle_look_angles. Passing a handle after it has already been freed
/// is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_look_angles_free(look_angles: *mut SidereonLookAngles) {
    ffi_boundary("sidereon_look_angles_free", (), || {
        free_boxed(look_angles);
    });
}

/// Release a pass-list handle. Null is a no-op. A non-null handle must come
/// from sidereon_tle_find_passes and must be freed exactly once with this
/// function.
///
/// Safety: passes must be NULL or a live handle from sidereon_tle_find_passes.
/// Passing a handle after it has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_pass_list_free(passes: *mut SidereonPassList) {
    ffi_boundary("sidereon_pass_list_free", (), || {
        free_boxed(passes);
    });
}

/// Release a ground-track handle. Null is a no-op. A non-null handle must come
/// from sidereon_tle_ground_track and must be freed exactly once with this
/// function.
///
/// Safety: track must be NULL or a live handle from sidereon_tle_ground_track.
/// Passing a handle after it has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ground_track_free(track: *mut SidereonGroundTrack) {
    ffi_boundary("sidereon_ground_track_free", (), || {
        free_boxed(track);
    });
}

/// Release a constellation-visibility handle. Null is a no-op. A non-null handle
/// must come from sidereon_visible_from_satellites and must be freed exactly once
/// with this function.
///
/// Safety: visible must be NULL or a live handle from
/// sidereon_visible_from_satellites. Passing a handle after it has already been
/// freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visible_list_free(visible: *mut SidereonVisibleList) {
    ffi_boundary("sidereon_visible_list_free", (), || {
        free_boxed(visible);
    });
}

/// Release a batched propagation handle. Null is a no-op. A non-null handle
/// must come from sidereon_propagate_tle_batch and must be freed exactly once
/// with this function.
///
/// Safety: batch must be NULL or a live handle from
/// sidereon_propagate_tle_batch. Passing a handle after it has already been
/// freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_propagation_free(
    batch: *mut SidereonTleBatchPropagation,
) {
    ffi_boundary("sidereon_tle_batch_propagation_free", (), || {
        free_boxed(batch);
    });
}

/// Release a batched look-angle handle. Null is a no-op. A non-null handle must
/// come from sidereon_tle_batch_look_angles and must be freed exactly once with
/// this function.
///
/// Safety: batch must be NULL or a live handle from
/// sidereon_tle_batch_look_angles. Passing a handle after it has already been
/// freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_look_angles_free(
    batch: *mut SidereonTleBatchLookAngles,
) {
    ffi_boundary("sidereon_tle_batch_look_angles_free", (), || {
        free_boxed(batch);
    });
}

/// Release a batched ground-track handle. Null is a no-op. A non-null handle
/// must come from sidereon_tle_batch_ground_tracks and must be freed exactly
/// once with this function.
///
/// Safety: batch must be NULL or a live handle from
/// sidereon_tle_batch_ground_tracks. Passing a handle after it has already been
/// freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tle_batch_ground_tracks_free(
    batch: *mut SidereonTleBatchGroundTracks,
) {
    ffi_boundary("sidereon_tle_batch_ground_tracks_free", (), || {
        free_boxed(batch);
    });
}

/// Dense satellite pass list. Opaque to C. Create with
/// sidereon_tle_find_passes and release with sidereon_pass_list_free.
pub struct SidereonPassList {
    pub(crate) inner: Vec<sidereon::passes::SatellitePass>,
}

/// Initialize pass-finder options with engine defaults.
///
/// Safety: out_options must point to a SidereonPassFinderOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_pass_finder_options_init(
    out_options: *mut SidereonPassFinderOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_pass_finder_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_pass_finder_options_init",
                "out_options"
            ));
            *out_options = default_pass_finder_options();
            SidereonStatus::Ok
        },
    )
}

/// Per-epoch sub-satellite (ground-track) point arc. Opaque to C. Create with
/// sidereon_tle_ground_track and release with sidereon_ground_track_free.
pub struct SidereonGroundTrack {
    pub(crate) inner: Vec<Wgs84Geodetic>,
}

/// Find the satellites of a constellation visible above min_elevation_deg from a
/// ground station at one UTC unix-microsecond instant. tles is an array of count
/// live TLE handles (each carrying its own opsmode from sidereon_tle_load); ids
/// is a parallel array of count null-terminated C strings, where `ids[i]` labels
/// `tles[i]` and becomes the result's catalog_number. Each id must be a non-empty
/// string of 1..=64 bytes (MAX_VISIBLE_ID_BYTES, excluding the NUL terminator);
/// an empty id, or one not NUL-terminated within 64 bytes, yields
/// SIDEREON_STATUS_INVALID_ARGUMENT, matching the other id-accepting entry
/// points. The error of a satellite that cannot be computed ends the call; the
/// result is sorted by elevation descending. On success writes a newly owned handle to
/// *out_visible. Release it with sidereon_visible_list_free.
///
/// Safety: tles must point to count live TLE handle pointers; ids must point to
/// count null-terminated C-string pointers; station must point to a
/// SidereonGroundStation; out_visible must point to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_visible_from_satellites(
    tles: *const *const SidereonTle,
    ids: *const *const c_char,
    count: usize,
    station: *const SidereonGroundStation,
    epoch_unix_us: i64,
    min_elevation_deg: f64,
    out_visible: *mut *mut SidereonVisibleList,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_visible_from_satellites",
        SidereonStatus::Panic,
        || {
            let out_visible = c_try!(require_out(
                out_visible,
                "sidereon_visible_from_satellites",
                "out_visible"
            ));
            *out_visible = ptr::null_mut();
            let station = c_try!(require_ref(
                station,
                "sidereon_visible_from_satellites",
                "station"
            ));
            let tle_ptrs = c_try!(require_slice(
                tles,
                count,
                "sidereon_visible_from_satellites",
                "tles"
            ));
            let id_ptrs = c_try!(require_slice(
                ids,
                count,
                "sidereon_visible_from_satellites",
                "ids"
            ));
            let mut satellites = Vec::with_capacity(tle_ptrs.len());
            for (idx, tle_ptr) in tle_ptrs.iter().enumerate() {
                let tle = c_try!(require_ref(
                    *tle_ptr,
                    "sidereon_visible_from_satellites",
                    &format!("tles[{idx}]")
                ));
                satellites.push(tle.satellite.clone());
            }
            let mut id_strings = Vec::with_capacity(id_ptrs.len());
            for (idx, id_ptr) in id_ptrs.iter().enumerate() {
                id_strings.push(c_try!(parse_bounded_c_string(
                    "sidereon_visible_from_satellites",
                    &format!("ids[{idx}]"),
                    *id_ptr,
                    MAX_VISIBLE_ID_BYTES,
                )));
            }
            let inner = c_try!(visible_from_satellites(
                &satellites,
                &id_strings,
                ground_station_from_c(station),
                UtcInstant::from_unix_microseconds(epoch_unix_us),
                min_elevation_deg,
            )
            .map_err(|err| map_pass_error("sidereon_visible_from_satellites", err)));
            write_boxed_handle(out_visible, SidereonVisibleList { inner });
            SidereonStatus::Ok
        },
    )
}

pub(crate) fn map_look_angle_error(fn_name: &str, err: LookAngleError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::LookAngle,
        fn_name,
        look_angle_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    match err {
        LookAngleError::InvalidInput { .. } => SidereonStatus::InvalidArgument,
        LookAngleError::Init(_) | LookAngleError::Propagate(_) => SidereonStatus::Solve,
        LookAngleError::FrameTransform(_) => status_or_ut1(&err, SidereonStatus::Solve),
    }
}

fn parse_tle_handle(
    fn_name: &str,
    line1: *const c_char,
    line2: *const c_char,
    opsmode: u32,
    policy: TlePolicy,
) -> Result<SidereonTle, SidereonStatus> {
    let line1 = tle_line_from_c(fn_name, "line1", line1)?;
    let line2 = tle_line_from_c(fn_name, "line2", line2)?;
    let mode = tle_ops_mode_from_c(fn_name, opsmode)?;
    let parsed = sidereon_tle::parse_with_policy(&line1, &line2, policy).map_err(|err| {
        set_last_error(format!("{fn_name}: {err}"));
        SidereonStatus::InvalidArgument
    })?;
    let (satellite, _) = Satellite::from_tle_with_policy(&line1, &line2, mode, policy)
        .map_err(|err| map_sgp4_error(fn_name, err))?;
    Ok(SidereonTle {
        id: parsed.elements.catalog_number.clone(),
        elements: Some(parsed.elements),
        satellite,
        checksum_warnings: parsed.checksum_warnings,
    })
}

/// Wrap a core `NamedSatellite` (from `parse_tle_file`) into the binding's TLE
/// record. The core satellite was already SGP4-initialized from its source
/// lines, so re-parsing `line1`/`line2` here only recovers the element metadata
/// and any advisory checksum warnings; the cached satellite is reused as-is.
fn named_satellite_to_record(
    fn_name: &str,
    named: NamedSatellite,
) -> Result<SidereonTleFileRecord, SidereonStatus> {
    let NamedSatellite {
        name,
        satellite,
        line_number,
        checksum_warnings,
    } = named;
    // The file reader already applied its checksum policy and kept the
    // findings it accepted; the element fields read the same under both
    // policies, so the lenient re-read only recovers them.
    let parsed =
        sidereon_tle::parse_with_policy(satellite.line1(), satellite.line2(), TlePolicy::Lenient)
            .map_err(|err| {
            set_last_error(format!("{fn_name}: {err}"));
            SidereonStatus::InvalidArgument
        })?;
    Ok(SidereonTleFileRecord {
        name,
        line_number,
        tle: SidereonTle {
            id: parsed.elements.catalog_number.clone(),
            elements: Some(parsed.elements),
            satellite,
            checksum_warnings,
        },
    })
}

fn tle_metadata_to_c(elements: &TleElements) -> SidereonTleMetadata {
    SidereonTleMetadata {
        catalog_number: fixed_c_chars(&elements.catalog_number),
        classification: fixed_c_chars(&elements.classification),
        international_designator: fixed_c_chars(&elements.international_designator),
        epoch_year: elements.epoch_year,
        epoch_day_of_year: elements.epoch_day_of_year,
        inclination_deg: elements.inclination_deg,
        raan_deg: elements.raan_deg,
        eccentricity: elements.eccentricity,
        arg_perigee_deg: elements.arg_perigee_deg,
        mean_anomaly_deg: elements.mean_anomaly_deg,
        mean_motion_rev_per_day: elements.mean_motion,
        mean_motion_dot: elements.mean_motion_dot,
        mean_motion_double_dot: elements.mean_motion_double_dot,
        bstar: elements.bstar,
        has_ephemeris_type: elements.ephemeris_type.is_some(),
        ephemeris_type: elements.ephemeris_type.unwrap_or(0),
        has_elset_number: elements.elset_number.is_some(),
        elset_number: elements.elset_number.unwrap_or(0),
        has_rev_number: elements.rev_number.is_some(),
        rev_number: elements.rev_number.unwrap_or(0),
    }
}

fn checksum_warning_to_c(warning: &ChecksumWarning) -> SidereonTleChecksumWarning {
    let line_number = if warning.line_label == "line 1" { 1 } else { 2 };
    let (kind, found) = match warning.kind {
        ChecksumWarningKind::Mismatch { expected } => {
            (SidereonTleChecksumWarningKind::Mismatch, expected)
        }
        ChecksumWarningKind::NotDigit { found } => {
            (SidereonTleChecksumWarningKind::NotDigit, found as u8)
        }
        ChecksumWarningKind::Missing => (SidereonTleChecksumWarningKind::Missing, 0),
    };
    SidereonTleChecksumWarning {
        line_number,
        kind,
        found,
        computed: warning.computed,
    }
}

pub(crate) fn tle_policy_from_c(fn_name: &str, policy: u32) -> Result<TlePolicy, SidereonStatus> {
    match policy {
        x if x == SidereonTlePolicy::Strict as u32 => Ok(TlePolicy::Strict),
        x if x == SidereonTlePolicy::Lenient as u32 => Ok(TlePolicy::Lenient),
        other => {
            set_last_error(format!("{fn_name}: unknown TLE policy {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn prediction_to_c(prediction: &Prediction) -> SidereonTemeState {
    SidereonTemeState {
        position_km: prediction.position,
        velocity_km_s: prediction.velocity,
    }
}

pub(crate) fn visible_satellite_to_c(sat: &VisibleSatellite) -> SidereonVisibleSatellite {
    SidereonVisibleSatellite {
        // The explicit turbofish ties the fixed buffer to VISIBLE_ID_C_BYTES, so
        // the struct's literal `[c_char; 65]` and the constant cannot drift apart
        // without a compile error.
        catalog_number: fixed_c_chars::<VISIBLE_ID_C_BYTES>(&sat.catalog_number),
        azimuth_deg: sat.azimuth_deg,
        elevation_deg: sat.elevation_deg,
        range_km: sat.range_km,
        position_km: sat.position_km,
    }
}

unsafe fn tle_pair_satellites_from_c(
    fn_name: &str,
    tles: *const SidereonTlePair,
    tle_count: usize,
    opsmode: u32,
) -> Result<Vec<Satellite>, SidereonStatus> {
    let raw_tles = require_slice(tles, tle_count, fn_name, "tles")?;
    validate_element_count::<Satellite>(fn_name, "tle_count", raw_tles.len())?;
    let mode = tle_ops_mode_from_c(fn_name, opsmode)?;
    let mut satellites = Vec::with_capacity(raw_tles.len());
    for (idx, row) in raw_tles.iter().enumerate() {
        let line1 = tle_line_from_c(fn_name, &format!("tles[{idx}].line1"), row.line1)?;
        let line2 = tle_line_from_c(fn_name, &format!("tles[{idx}].line2"), row.line2)?;
        let satellite = Satellite::from_tle_with_opsmode(&line1, &line2, mode).map_err(|err| {
            set_last_error(format!("{fn_name}: satellite {idx}: {err}"));
            record_sgp4_error(&err);
            match err {
                Sgp4Error::InvalidInput { .. } => SidereonStatus::InvalidArgument,
                Sgp4Error::NonFiniteOutput { .. } => SidereonStatus::Solve,
                Sgp4Error::InvalidTle(_) => SidereonStatus::InvalidArgument,
                Sgp4Error::Sgp4 { .. } => SidereonStatus::Solve,
                Sgp4Error::ResonanceStepBudget { .. } => SidereonStatus::Solve,
            }
        })?;
        satellites.push(satellite);
    }
    Ok(satellites)
}

fn unwrap_look_batch<T>(
    fn_name: &str,
    results: Vec<Result<Vec<T>, LookAngleError>>,
) -> Result<Vec<Vec<T>>, SidereonStatus> {
    results
        .into_iter()
        .enumerate()
        .map(|(idx, arc)| {
            arc.map_err(|err| {
                let text = format!("{fn_name}: satellite {idx}: {err}");
                let status = map_look_angle_error(fn_name, err);
                set_last_error(text);
                status
            })
        })
        .collect()
}

pub(crate) fn map_sgp4_error(fn_name: &str, err: Sgp4Error) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    record_sgp4_error(&err);
    match err {
        Sgp4Error::InvalidInput { .. } => SidereonStatus::InvalidArgument,
        Sgp4Error::NonFiniteOutput { .. } => SidereonStatus::Solve,
        Sgp4Error::InvalidTle(_) => SidereonStatus::InvalidArgument,
        Sgp4Error::Sgp4 { .. } => SidereonStatus::Solve,
        Sgp4Error::ResonanceStepBudget { .. } => SidereonStatus::Solve,
    }
}

fn map_decay_latched_error(fn_name: &str, err: DecayLatchedError) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    if let DecayLatchedError::Propagation(ref propagation_error) = err {
        record_sgp4_error(propagation_error);
    }
    match err {
        DecayLatchedError::Decayed { .. } => SidereonStatus::Solve,
        DecayLatchedError::Propagation(err) => match err {
            Sgp4Error::InvalidInput { .. } => SidereonStatus::InvalidArgument,
            Sgp4Error::NonFiniteOutput { .. }
            | Sgp4Error::Sgp4 { .. }
            | Sgp4Error::InvalidTle(_) => SidereonStatus::Solve,
            Sgp4Error::ResonanceStepBudget { .. } => SidereonStatus::Solve,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        clear_engine_error, snapshot_engine_error_for_test, SidereonEngineErrorFamily,
    };
    use serde_json::json;
    use sidereon_core::astro::frames::transforms::FrameTransformError;
    use sidereon_core::astro::passes::LookAngleError;
    use sidereon_core::astro::sgp4::{Error as Sgp4Error, Sgp4InputErrorKind};
    use sidereon_core::astro::time::DegradeReason;

    #[test]
    fn test_sgp4_error_value_variants() {
        let cases = [
            (
                Sgp4Error::InvalidInput {
                    field: "eccentricity",
                    kind: Sgp4InputErrorKind::OutOfRange,
                },
                json!({
                    "kind": "invalid_input",
                    "fields": { "field": "eccentricity", "kind": "out_of_range" }
                }),
            ),
            (
                Sgp4Error::NonFiniteOutput { field: "velocity" },
                json!({
                    "kind": "non_finite_output",
                    "fields": { "field": "velocity" }
                }),
            ),
            (
                Sgp4Error::InvalidTle("checksum mismatch".to_string()),
                json!({
                    "kind": "invalid_tle",
                    "fields": { "message": "checksum mismatch" }
                }),
            ),
            (
                Sgp4Error::Sgp4 { code: 6 },
                json!({
                    "kind": "sgp4",
                    "fields": { "code": 6 }
                }),
            ),
            (
                Sgp4Error::ResonanceStepBudget { budget: 1000 },
                json!({
                    "kind": "resonance_step_budget",
                    "fields": { "budget": 1000 }
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(sgp4_error_value(&err), expected);
        }
    }

    #[test]
    fn test_look_angle_error_value_variants() {
        let cases = [
            (
                LookAngleError::InvalidInput {
                    field: "ground_station.latitude_deg",
                    reason: "out of range",
                },
                json!({
                    "kind": "invalid_input",
                    "fields": {
                        "field": "ground_station.latitude_deg",
                        "reason": "out of range"
                    }
                }),
            ),
            (
                LookAngleError::Init(Sgp4Error::InvalidTle("corrupt line 2".to_string())),
                json!({
                    "kind": "init",
                    "fields": {
                        "cause": {
                            "kind": "invalid_tle",
                            "fields": { "message": "corrupt line 2" }
                        }
                    }
                }),
            ),
            (
                LookAngleError::Propagate(Sgp4Error::NonFiniteOutput { field: "position" }),
                json!({
                    "kind": "propagate",
                    "fields": {
                        "cause": {
                            "kind": "non_finite_output",
                            "fields": { "field": "position" }
                        }
                    }
                }),
            ),
            (
                LookAngleError::FrameTransform(FrameTransformError::Ut1OutsideCoverage {
                    reason: DegradeReason::BeforeCoverage,
                }),
                json!({
                    "kind": "frame_transform",
                    "fields": {
                        "cause": {
                            "kind": "ut1_outside_coverage",
                            "fields": { "reason": "before_coverage" }
                        }
                    }
                }),
            ),
        ];

        for (err, expected) in cases {
            assert_eq!(look_angle_error_value(&err), expected);
        }
    }

    #[test]
    fn test_tle_find_passes_and_look_angles_lifecycle() {
        clear_engine_error();

        let l1 = b"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993\0";
        let l2 = b"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106\0";

        let mut tle: *mut SidereonTle = ptr::null_mut();
        let status = unsafe {
            sidereon_tle_load(
                l1.as_ptr() as *const c_char,
                l2.as_ptr() as *const c_char,
                0,
                &mut tle,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!tle.is_null());

        let station = SidereonGroundStation {
            latitude_deg: 51.5074,
            longitude_deg: -0.1278,
            altitude_m: 80.0,
        };
        let start_unix_us = 1_530_619_200_000_000i64; // 2018-07-03 12:00:00 UTC
        let end_unix_us = 1_530_705_600_000_000i64; // 2018-07-04 12:00:00 UTC (+24h)
        let mut options = std::mem::MaybeUninit::<SidereonPassFinderOptions>::uninit();
        let status = unsafe { sidereon_pass_finder_options_init(options.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::Ok);
        let mut options = unsafe { options.assume_init() };
        options.elevation_mask_deg = 0.0;
        options.step_seconds = 10.0;
        options.time_tolerance_s = 1.0e-3;

        // 1. Valid control: create and hold live handle in SEPARATE pointer
        let mut live_passes: *mut SidereonPassList = ptr::null_mut();
        let status = unsafe {
            sidereon_tle_find_passes(
                tle,
                &station,
                start_unix_us,
                end_unix_us,
                &options,
                &mut live_passes,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!live_passes.is_null());
        assert!(snapshot_engine_error_for_test().is_none());

        // 2. Real producer refusal for Pass: station latitude out of range
        let invalid_station = SidereonGroundStation {
            latitude_deg: 150.0,
            longitude_deg: 0.0,
            altitude_m: 0.0,
        };
        let mut failure_out: *mut SidereonPassList = ptr::null_mut();
        let status = unsafe {
            sidereon_tle_find_passes(
                tle,
                &invalid_station,
                start_unix_us,
                end_unix_us,
                &options,
                &mut failure_out,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(failure_out.is_null()); // Live pointer not clobbered

        let (info, payload) = snapshot_engine_error_for_test().expect("engine error recorded");
        assert_eq!(info.family, SidereonEngineErrorFamily::Pass);
        let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
        assert_eq!(v["family"], "pass");
        assert_eq!(v["operation"], "sidereon_tle_find_passes");
        assert_eq!(v["error"]["kind"], "invalid_input");
        assert_eq!(v["error"]["fields"]["field"], "ground_station.latitude_deg");
        assert_eq!(v["error"]["fields"]["reason"], "out of range");

        // 3. Real producer refusal for LookAngle: station latitude out of range
        let mut failure_looks: *mut SidereonLookAngles = ptr::null_mut();
        let epochs = [start_unix_us];
        let status = unsafe {
            sidereon_tle_look_angles(
                tle,
                &invalid_station,
                epochs.as_ptr(),
                1,
                &mut failure_looks,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(failure_looks.is_null());

        let (info, payload) = snapshot_engine_error_for_test().expect("engine error recorded");
        assert_eq!(info.family, SidereonEngineErrorFamily::LookAngle);
        let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
        assert_eq!(v["family"], "look_angle");
        assert_eq!(v["operation"], "sidereon_tle_look_angles");
        assert_eq!(v["error"]["kind"], "invalid_input");
        assert_eq!(v["error"]["fields"]["field"], "ground_station.latitude_deg");
        assert_eq!(v["error"]["fields"]["reason"], "out of range");

        // 4. Trigger failure again to test retention across ACTUALLY LIVE getters and free
        let status = unsafe {
            sidereon_tle_find_passes(
                tle,
                &invalid_station,
                start_unix_us,
                end_unix_us,
                &options,
                &mut failure_out,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(failure_out.is_null());

        let (base_info, base_payload) =
            snapshot_engine_error_for_test().expect("engine error recorded before getters");
        assert_eq!(base_info.family, SidereonEngineErrorFamily::Pass);

        // Call count on the live handle
        let mut count = 0usize;
        let status = unsafe { sidereon_pass_list_count(live_passes, &mut count) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(count > 0);
        let (info_after_count, payload_after_count) =
            snapshot_engine_error_for_test().expect("retained across count");
        assert_eq!(info_after_count.family, base_info.family);
        assert_eq!(info_after_count.payload_len, base_info.payload_len);
        assert_eq!(payload_after_count.as_bytes(), base_payload.as_bytes());

        // Short buffer query on the live handle: out non-null with len 0 returns InvalidArgument
        let mut dummy = [SidereonSatellitePass {
            aos_unix_us: 0,
            los_unix_us: 0,
            culmination_unix_us: 0,
            max_elevation_deg: 0.0,
            duration_s: 0.0,
        }];
        let mut out_written = 999usize;
        let mut out_required = 0usize;
        let status = unsafe {
            sidereon_pass_list_values(
                live_passes,
                dummy.as_mut_ptr(),
                0,
                &mut out_written,
                &mut out_required,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(out_written, 0);
        assert_eq!(out_required, count);
        let (info_after_short, payload_after_short) =
            snapshot_engine_error_for_test().expect("retained across short copy");
        assert_eq!(info_after_short.family, base_info.family);
        assert_eq!(info_after_short.payload_len, base_info.payload_len);
        assert_eq!(payload_after_short.as_bytes(), base_payload.as_bytes());

        // Full buffer copy
        let mut passes_buf = vec![
            SidereonSatellitePass {
                aos_unix_us: 0,
                los_unix_us: 0,
                culmination_unix_us: 0,
                max_elevation_deg: 0.0,
                duration_s: 0.0,
            };
            count
        ];
        let status = unsafe {
            sidereon_pass_list_values(
                live_passes,
                passes_buf.as_mut_ptr(),
                count,
                &mut out_written,
                &mut out_required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(out_written, count);
        assert_eq!(out_required, count);
        let (info_after_full, payload_after_full) =
            snapshot_engine_error_for_test().expect("retained across full copy");
        assert_eq!(info_after_full.family, base_info.family);
        assert_eq!(info_after_full.payload_len, base_info.payload_len);
        assert_eq!(payload_after_full.as_bytes(), base_payload.as_bytes());

        // Free live handle
        unsafe { sidereon_pass_list_free(live_passes) };

        // FULL payload retained after ACTUALLY LIVE getters and free!
        let (info_after_free, payload_after_free) = snapshot_engine_error_for_test()
            .expect("engine error retained across live getters and free");
        assert_eq!(info_after_free.family, base_info.family);
        assert_eq!(info_after_free.payload_len, base_info.payload_len);
        assert_eq!(payload_after_free.as_bytes(), base_payload.as_bytes());
        let v: serde_json::Value = serde_json::from_str(&payload_after_free).expect("valid json");
        assert_eq!(v["family"], "pass");
        assert_eq!(v["operation"], "sidereon_tle_find_passes");
        assert_eq!(v["error"]["kind"], "invalid_input");

        // 5. Early NULL clear (seeded via real producer refusal)
        let status = unsafe {
            sidereon_tle_find_passes(
                tle,
                &invalid_station,
                start_unix_us,
                end_unix_us,
                &options,
                &mut failure_out,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(snapshot_engine_error_for_test().is_some());

        let status = unsafe {
            sidereon_tle_find_passes(
                ptr::null(),
                &station,
                start_unix_us,
                end_unix_us,
                &options,
                ptr::null_mut(),
            )
        };
        assert_eq!(status, SidereonStatus::NullPointer);
        assert!(snapshot_engine_error_for_test().is_none());

        // 6. Success reset (seeded via real producer refusal)
        let status = unsafe {
            sidereon_tle_find_passes(
                tle,
                &invalid_station,
                start_unix_us,
                end_unix_us,
                &options,
                &mut failure_out,
            )
        };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(snapshot_engine_error_for_test().is_some());

        let mut live_passes2: *mut SidereonPassList = ptr::null_mut();
        let status = unsafe {
            sidereon_tle_find_passes(
                tle,
                &station,
                start_unix_us,
                end_unix_us,
                &options,
                &mut live_passes2,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(snapshot_engine_error_for_test().is_none());

        unsafe { sidereon_pass_list_free(live_passes2) };
        unsafe { sidereon_tle_free(tle) };
    }

    #[test]
    fn test_tle_find_passes_rejects_out_of_range_endpoints() {
        clear_engine_error();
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
        let station = SidereonGroundStation {
            latitude_deg: 51.5074,
            longitude_deg: -0.1278,
            altitude_m: 80.0,
        };
        let valid_unix_us = 1_530_619_200_000_000i64;

        for (start, end) in [(i64::MIN, valid_unix_us), (valid_unix_us, i64::MAX)] {
            clear_engine_error();
            let mut passes: *mut SidereonPassList = ptr::null_mut();
            let status = unsafe {
                sidereon_tle_find_passes(tle, &station, start, end, ptr::null(), &mut passes)
            };
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert!(passes.is_null());
            let (info, payload) = snapshot_engine_error_for_test().expect("engine error recorded");
            assert_eq!(info.family, SidereonEngineErrorFamily::Pass);
            let v: serde_json::Value = serde_json::from_str(&payload).expect("valid json");
            assert_eq!(v["error"]["kind"], "invalid_input");
            assert_eq!(v["error"]["fields"]["field"], "datetime");
            assert_eq!(v["error"]["fields"]["reason"], "invalid UTC instant");
        }
        unsafe { sidereon_tle_free(tle) };
    }

    #[test]
    fn test_tle_batch_ground_tracks_matches_single_satellite() {
        let l1 = b"1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993\0";
        let l2 = b"2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106\0";
        let pair = SidereonTlePair {
            line1: l1.as_ptr() as *const c_char,
            line2: l2.as_ptr() as *const c_char,
        };
        let pairs = [pair, pair];
        let epochs = [1_530_619_200_000_000i64, 1_530_619_260_000_000i64];

        let mut tle: *mut SidereonTle = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_tle_load(pair.line1, pair.line2, 0, &mut tle) },
            SidereonStatus::Ok
        );
        let mut single_track: *mut SidereonGroundTrack = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_ground_track(tle, epochs.as_ptr(), epochs.len(), &mut single_track)
            },
            SidereonStatus::Ok
        );
        let mut single_vals = vec![
            SidereonGeodetic {
                lat_rad: 0.0,
                lon_rad: 0.0,
                height_m: 0.0
            };
            epochs.len()
        ];
        let (mut sw, mut sr) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_ground_track_values(
                    single_track,
                    single_vals.as_mut_ptr(),
                    single_vals.len(),
                    &mut sw,
                    &mut sr,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(sw, epochs.len());

        for parallel in [false, true] {
            let mut batch: *mut SidereonTleBatchGroundTracks = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_tle_batch_ground_tracks(
                        pairs.as_ptr(),
                        pairs.len(),
                        epochs.as_ptr(),
                        epochs.len(),
                        0,
                        parallel,
                        &mut batch,
                    )
                },
                SidereonStatus::Ok
            );
            let (mut sats, mut eps) = (0, 0);
            assert_eq!(
                unsafe { sidereon_tle_batch_ground_tracks_shape(batch, &mut sats, &mut eps) },
                SidereonStatus::Ok
            );
            assert_eq!((sats, eps), (pairs.len(), epochs.len()));

            let (mut written, mut required) = (0, 0);
            assert_eq!(
                unsafe {
                    sidereon_tle_batch_ground_tracks_values(
                        batch,
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!((written, required), (0, pairs.len() * epochs.len()));

            let mut vals = vec![
                SidereonGeodetic {
                    lat_rad: 0.0,
                    lon_rad: 0.0,
                    height_m: 0.0
                };
                required
            ];
            assert_eq!(
                unsafe {
                    sidereon_tle_batch_ground_tracks_values(
                        batch,
                        vals.as_mut_ptr(),
                        vals.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(written, vals.len());
            for sat_idx in 0..pairs.len() {
                for ep_idx in 0..epochs.len() {
                    let row = vals[sat_idx * epochs.len() + ep_idx];
                    let expected = single_vals[ep_idx];
                    assert_eq!(row.lat_rad.to_bits(), expected.lat_rad.to_bits());
                    assert_eq!(row.lon_rad.to_bits(), expected.lon_rad.to_bits());
                    assert_eq!(row.height_m.to_bits(), expected.height_m.to_bits());
                }
            }
            unsafe { sidereon_tle_batch_ground_tracks_free(batch) };
        }

        // An epoch out of range is an invalid argument, as for one satellite.
        let bad_epochs = [i64::MAX];
        let mut bad_batch: *mut SidereonTleBatchGroundTracks = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_batch_ground_tracks(
                    pairs.as_ptr(),
                    pairs.len(),
                    bad_epochs.as_ptr(),
                    bad_epochs.len(),
                    0,
                    false,
                    &mut bad_batch,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(bad_batch.is_null());

        unsafe {
            sidereon_tle_batch_ground_tracks_free(ptr::null_mut());
            sidereon_ground_track_free(single_track);
            sidereon_tle_free(tle);
        }
    }

    #[test]
    fn exact_passes_look_angles_at_instants_and_utc_epoch_match_engine_bitwise() {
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
        let station = SidereonGroundStation {
            latitude_deg: 37.7749,
            longitude_deg: -122.4194,
            altitude_m: 15.0,
        };
        let core_station = ground_station_from_c(&station);
        // 2018-07-03 00:00:00 UTC .. +24h (inside UT1 table, near TLE epoch).
        let start_us: i64 = 1_530_576_000_000_000;
        let end_us: i64 = start_us + 86_400 * 1_000_000;

        let core_tle_ref = unsafe { &*tle };
        let core_exact = find_exact_passes_for_satellite(
            &core_tle_ref.satellite,
            core_station,
            UtcInstant::from_unix_microseconds(start_us),
            UtcInstant::from_unix_microseconds(end_us),
            PassFinderOptions::default(),
        )
        .unwrap();
        assert!(!core_exact.is_empty());

        // Single TLE exact passes (default options).
        let mut pass_list: *mut SidereonExactPassList = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_find_exact_passes(
                    tle,
                    &station,
                    start_us,
                    end_us,
                    ptr::null(),
                    &mut pass_list,
                )
            },
            SidereonStatus::Ok
        );
        let mut count = 0usize;
        assert_eq!(
            unsafe { sidereon_exact_pass_list_count(pass_list, &mut count) },
            SidereonStatus::Ok
        );
        assert_eq!(count, core_exact.len());
        let mut c_passes = vec![
            SidereonExactSatellitePass {
                aos: crate::rinex_clock::absent_clock_epoch(),
                los: crate::rinex_clock::absent_clock_epoch(),
                culmination: crate::rinex_clock::absent_clock_epoch(),
                max_elevation_deg: 0.0,
            };
            count
        ];
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            unsafe {
                sidereon_exact_pass_list_values(
                    pass_list,
                    c_passes.as_mut_ptr(),
                    c_passes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, core_exact.len());
        for (c_pass, core_pass) in c_passes.iter().zip(core_exact.iter()) {
            let exp = exact_satellite_pass_to_c(core_pass);
            assert_eq!(c_pass.aos.scale, exp.aos.scale);
            assert_eq!(c_pass.aos.representation, exp.aos.representation);
            assert_eq!(c_pass.aos.jd_whole.to_bits(), exp.aos.jd_whole.to_bits());
            assert_eq!(
                c_pass.aos.jd_fraction.to_bits(),
                exp.aos.jd_fraction.to_bits()
            );
            assert_eq!(
                c_pass.culmination.jd_whole.to_bits(),
                exp.culmination.jd_whole.to_bits()
            );
            assert_eq!(
                c_pass.culmination.jd_fraction.to_bits(),
                exp.culmination.jd_fraction.to_bits()
            );
            assert_eq!(c_pass.los.jd_whole.to_bits(), exp.los.jd_whole.to_bits());
            assert_eq!(
                c_pass.los.jd_fraction.to_bits(),
                exp.los.jd_fraction.to_bits()
            );
            assert_eq!(
                c_pass.max_elevation_deg.to_bits(),
                exp.max_elevation_deg.to_bits()
            );
        }

        // Exact pass -> UTC pass conversion matches ExactSatellitePass::to_utc_pass bit for bit.
        let mut utc_passes = vec![
            SidereonSatellitePass {
                aos_unix_us: 0,
                los_unix_us: 0,
                culmination_unix_us: 0,
                max_elevation_deg: 0.0,
                duration_s: 0.0,
            };
            count
        ];
        assert_eq!(
            unsafe {
                sidereon_exact_pass_list_to_utc_passes(
                    pass_list,
                    utc_passes.as_mut_ptr(),
                    utc_passes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        for (c_utc, core_pass) in utc_passes.iter().zip(core_exact.iter()) {
            let exp_utc = satellite_pass_to_c(&core_pass.to_utc_pass().unwrap());
            assert_eq!(c_utc.aos_unix_us, exp_utc.aos_unix_us);
            assert_eq!(c_utc.los_unix_us, exp_utc.los_unix_us);
            assert_eq!(c_utc.culmination_unix_us, exp_utc.culmination_unix_us);
            assert_eq!(
                c_utc.max_elevation_deg.to_bits(),
                exp_utc.max_elevation_deg.to_bits()
            );
            assert_eq!(c_utc.duration_s.to_bits(), exp_utc.duration_s.to_bits());
        }

        // Batch exact passes (serial and parallel) match engine bit for bit.
        let pairs = [SidereonTlePair {
            line1: l1.as_ptr(),
            line2: l2.as_ptr(),
        }];
        for parallel in [false, true] {
            let mut batch: *mut SidereonTleBatchExactPasses = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_tle_batch_find_exact_passes(
                        pairs.as_ptr(),
                        pairs.len(),
                        &station,
                        start_us,
                        end_us,
                        SidereonTleOpsMode::Improved as u32,
                        parallel,
                        ptr::null(),
                        &mut batch,
                    )
                },
                SidereonStatus::Ok
            );
            let mut sat_count = 0;
            let mut p_count = 0;
            let mut degraded = 99;
            assert_eq!(
                unsafe { sidereon_tle_batch_exact_passes_satellite_count(batch, &mut sat_count) },
                SidereonStatus::Ok
            );
            assert_eq!(sat_count, 1);
            assert_eq!(
                unsafe { sidereon_tle_batch_exact_passes_pass_count(batch, 0, &mut p_count) },
                SidereonStatus::Ok
            );
            assert_eq!(p_count, core_exact.len());
            assert_eq!(
                unsafe { sidereon_tle_batch_exact_passes_ut1_degraded(batch, 0, &mut degraded) },
                SidereonStatus::Ok
            );
            assert_eq!(degraded, SidereonUt1Degradation::None as u32);
            let mut batch_passes = vec![c_passes[0]; p_count];
            assert_eq!(
                unsafe {
                    sidereon_tle_batch_exact_passes_values(
                        batch,
                        0,
                        batch_passes.as_mut_ptr(),
                        batch_passes.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                batch_passes[0].culmination.jd_fraction.to_bits(),
                c_passes[0].culmination.jd_fraction.to_bits()
            );
            // Out-of-range satellite_index returns InvalidArgument cleanly.
            assert_eq!(
                unsafe { sidereon_tle_batch_exact_passes_pass_count(batch, 1, &mut p_count) },
                SidereonStatus::InvalidArgument
            );
            unsafe { sidereon_tle_batch_exact_passes_free(batch) };
        }

        // Single, arc, and batch look angles at the three exact instants of pass 0.
        let instants = [c_passes[0].aos, c_passes[0].culmination, c_passes[0].los];
        let core_instants = [
            core_exact[0].aos,
            core_exact[0].culmination,
            core_exact[0].los,
        ];
        let expected_arc =
            look_angle_arc_at_instants(&core_tle_ref.satellite, core_station, &core_instants)
                .unwrap();

        // Single look angle at culmination.
        let mut single_look = SidereonLookAngle {
            azimuth_deg: 0.0,
            elevation_deg: 0.0,
            range_km: 0.0,
        };
        assert_eq!(
            unsafe {
                sidereon_tle_look_angle_at_instant(tle, &station, &instants[1], &mut single_look)
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            single_look.azimuth_deg.to_bits(),
            expected_arc[1].azimuth_deg.to_bits()
        );
        assert_eq!(
            single_look.elevation_deg.to_bits(),
            expected_arc[1].elevation_deg.to_bits()
        );
        assert_eq!(
            single_look.range_km.to_bits(),
            expected_arc[1].range_km.to_bits()
        );

        // Arc look angles at all 3 instants.
        let mut arc_handle: *mut SidereonLookAngles = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_look_angles_at_instants(
                    tle,
                    &station,
                    instants.as_ptr(),
                    instants.len(),
                    &mut arc_handle,
                )
            },
            SidereonStatus::Ok
        );
        let mut arc_vals = [single_look; 3];
        assert_eq!(
            unsafe {
                sidereon_look_angles_values(
                    arc_handle,
                    arc_vals.as_mut_ptr(),
                    arc_vals.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        for (c_look, exp) in arc_vals.iter().zip(expected_arc.iter()) {
            assert_eq!(c_look.azimuth_deg.to_bits(), exp.azimuth_deg.to_bits());
            assert_eq!(c_look.elevation_deg.to_bits(), exp.elevation_deg.to_bits());
            assert_eq!(c_look.range_km.to_bits(), exp.range_km.to_bits());
        }
        unsafe { sidereon_look_angles_free(arc_handle) };

        // Batch look angles at instants (serial and parallel).
        for parallel in [false, true] {
            let mut batch_looks: *mut SidereonTleBatchLookAngles = ptr::null_mut();
            assert_eq!(
                unsafe {
                    sidereon_tle_batch_look_angles_at_instants(
                        pairs.as_ptr(),
                        pairs.len(),
                        &station,
                        instants.as_ptr(),
                        instants.len(),
                        SidereonTleOpsMode::Improved as u32,
                        parallel,
                        &mut batch_looks,
                    )
                },
                SidereonStatus::Ok
            );
            let mut batch_vals = [single_look; 3];
            assert_eq!(
                unsafe {
                    sidereon_tle_batch_look_angles_values(
                        batch_looks,
                        batch_vals.as_mut_ptr(),
                        batch_vals.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            for (c_look, exp) in batch_vals.iter().zip(expected_arc.iter()) {
                assert_eq!(c_look.azimuth_deg.to_bits(), exp.azimuth_deg.to_bits());
                assert_eq!(c_look.elevation_deg.to_bits(), exp.elevation_deg.to_bits());
                assert_eq!(c_look.range_km.to_bits(), exp.range_km.to_bits());
            }
            unsafe { sidereon_tle_batch_look_angles_free(batch_looks) };
        }

        // pass_instant_to_utc_epoch matches engine bit for bit, and refuses leap second.
        let expected_utc_epoch = core_pass_instant_to_utc_epoch(core_exact[0].culmination).unwrap();
        let mut c_utc_epoch = SidereonRtklibEpoch::default();
        assert_eq!(
            unsafe { sidereon_pass_instant_to_utc_epoch(&instants[1], &mut c_utc_epoch) },
            SidereonStatus::Ok
        );
        assert_eq!(c_utc_epoch.whole_j2000_s, expected_utc_epoch.parts().0);
        assert_eq!(
            c_utc_epoch.fraction_s.to_bits(),
            expected_utc_epoch.parts().1.to_bits()
        );

        // End-to-end tropo slant delay at the converted culmination epoch.
        let receiver = SidereonGeodetic {
            lat_rad: station.latitude_deg.to_radians(),
            lon_rad: station.longitude_deg.to_radians(),
            height_m: station.altitude_m,
        };
        let mut met = SidereonMet {
            pressure_hpa: 0.0,
            temperature_k: 0.0,
            relative_humidity: 0.0,
        };
        assert_eq!(unsafe { sidereon_met_init(&mut met) }, SidereonStatus::Ok);
        let mut slant_m = 0.0;
        assert_eq!(
            unsafe {
                crate::tropo::sidereon_tropo_slant_delay_at_rtklib_epoch(
                    single_look.elevation_deg.to_radians(),
                    receiver,
                    &met,
                    c_utc_epoch,
                    &mut slant_m,
                )
            },
            SidereonStatus::Ok
        );
        let core_slant = sidereon_core::atmosphere::troposphere::tropo_slant_at_rtklib_epoch(
            expected_arc[1].elevation_deg.to_radians(),
            Wgs84Geodetic::new(receiver.lat_rad, receiver.lon_rad, receiver.height_m).unwrap(),
            Met::new(met.pressure_hpa, met.temperature_k, met.relative_humidity).unwrap(),
            expected_utc_epoch,
        )
        .unwrap();
        assert_eq!(slant_m.to_bits(), core_slant.to_bits());

        // Strict vs Permissive UT1 outside table (year 2100).
        let far_start_us: i64 = 4_102_444_800_000_000; // 2100-01-01T00:00:00Z
        let far_end_us: i64 = far_start_us + 7_200 * 1_000_000;
        let mut strict_far: *mut SidereonExactPassList = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_find_exact_passes(
                    tle,
                    &station,
                    far_start_us,
                    far_end_us,
                    ptr::null(),
                    &mut strict_far,
                )
            },
            SidereonStatus::Ut1OutsideCoverage
        );
        assert!(strict_far.is_null());

        let mut opt_v1 = std::mem::MaybeUninit::<SidereonExactPassOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_exact_pass_options_v1_init(opt_v1.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut opt_v1 = unsafe { opt_v1.assume_init() };
        opt_v1.permissive_ut1 = true;
        let mut perm_far: *mut SidereonExactPassList = ptr::null_mut();
        // With their drag term the elements have no state in 2100.
        assert_eq!(
            unsafe {
                sidereon_tle_find_exact_passes_with_validity(
                    tle,
                    &station,
                    far_start_us,
                    far_end_us,
                    &opt_v1,
                    &mut perm_far,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(perm_far.is_null());
        // Without drag the orbit lasts, and the window is searched.
        let dragless_l1 =
            CString::new("1 25544U 98067A   18184.80969102  .00001614  00000-0  00000-0 0  9999")
                .unwrap();
        let mut dragless: *mut SidereonTle = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_load(
                    dragless_l1.as_ptr(),
                    l2.as_ptr(),
                    SidereonTleOpsMode::Improved as u32,
                    &mut dragless,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe {
                sidereon_tle_find_exact_passes_with_validity(
                    dragless,
                    &station,
                    far_start_us,
                    far_end_us,
                    &opt_v1,
                    &mut perm_far,
                )
            },
            SidereonStatus::Ok
        );
        let mut deg = 0;
        assert_eq!(
            unsafe { sidereon_exact_pass_list_ut1_degraded(perm_far, &mut deg) },
            SidereonStatus::Ok
        );
        assert_eq!(deg, SidereonUt1Degradation::AfterCoverage as u32);
        unsafe {
            sidereon_exact_pass_list_free(perm_far);
            sidereon_tle_free(dragless);
        };

        // Leap second instant is refused by pass_instant_to_utc_epoch with Pass family.
        let leap_instant = Instant::parse_iso8601(
            "2016-12-31T23:59:60.5Z",
            TimeScale::Utc,
            sidereon_core::astro::time::Iso8601Options::default(),
        )
        .unwrap();
        let c_leap = crate::rinex_clock::instant_to_clock_epoch(&leap_instant);
        assert_eq!(
            unsafe { sidereon_pass_instant_to_utc_epoch(&c_leap, &mut c_utc_epoch) },
            SidereonStatus::InvalidArgument
        );
        let mut info = std::mem::MaybeUninit::<SidereonEngineErrorInfo>::uninit();
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { info.assume_init() }.family,
            SidereonEngineErrorFamily::Pass
        );

        unsafe {
            sidereon_exact_pass_list_free(pass_list);
            sidereon_exact_pass_list_free(ptr::null_mut());
            sidereon_tle_batch_exact_passes_free(ptr::null_mut());
            sidereon_tle_free(tle);
        }
    }

    #[test]
    fn tle_batch_look_angles_at_instants_records_exact_operation_name() {
        let l1 =
            CString::new("1 25544U 98067A   18184.80969102  .00001614  00000-0  31745-4 0  9993")
                .unwrap();
        let l2 =
            CString::new("2 25544  51.6414 295.8524 0003435 262.6267 204.2868 15.54005638121106")
                .unwrap();
        let pairs = [SidereonTlePair {
            line1: l1.as_ptr(),
            line2: l2.as_ptr(),
        }];
        let station = SidereonGroundStation {
            latitude_deg: 37.7749,
            longitude_deg: -122.4194,
            altitude_m: 16.0,
        };
        let far_instant = Instant::parse_iso8601(
            "2100-01-01T00:00:00Z",
            TimeScale::Utc,
            sidereon_core::astro::time::Iso8601Options::default(),
        )
        .unwrap();
        let far_epoch = crate::rinex_clock::instant_to_clock_epoch(&far_instant);

        let read_last_message = || -> String {
            let needed = unsafe { crate::sidereon_last_error_message(ptr::null_mut(), 0) };
            let mut buf = vec![0 as c_char; needed + 1];
            let written =
                unsafe { crate::sidereon_last_error_message(buf.as_mut_ptr(), buf.len()) };
            assert_eq!(written, needed);
            unsafe { CStr::from_ptr(buf.as_ptr()) }
                .to_str()
                .expect("utf-8 error message")
                .to_string()
        };

        let read_engine_payload = || -> serde_json::Value {
            let mut info = std::mem::MaybeUninit::<SidereonEngineErrorInfo>::uninit();
            assert_eq!(
                unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            let info = unsafe { info.assume_init() };
            assert_eq!(info.family, SidereonEngineErrorFamily::LookAngle);

            let mut written = 0;
            let mut required = 0;
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        ptr::null_mut(),
                        0,
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(required, info.payload_len);
            let mut bytes = vec![0u8; required];
            assert_eq!(
                unsafe {
                    sidereon_last_engine_error_payload(
                        bytes.as_mut_ptr(),
                        bytes.len(),
                        &mut written,
                        &mut required,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(written, required);
            serde_json::from_slice(&bytes).expect("valid retained engine error")
        };

        // Strict UT1 outside-coverage failure on sidereon_tle_batch_look_angles_at_instants.
        let mut batch: *mut SidereonTleBatchLookAngles = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_tle_batch_look_angles_at_instants(
                    pairs.as_ptr(),
                    pairs.len(),
                    &station,
                    &far_epoch,
                    1,
                    SidereonTleOpsMode::Improved as u32,
                    false,
                    &mut batch,
                )
            },
            SidereonStatus::Ut1OutsideCoverage
        );
        assert!(batch.is_null());
        let envelope = read_engine_payload();
        assert_eq!(
            envelope["operation"],
            "sidereon_tle_batch_look_angles_at_instants"
        );
        assert_eq!(envelope["family"], "look_angle");
        let msg = read_last_message();
        assert!(
            msg.starts_with("sidereon_tle_batch_look_angles_at_instants:"),
            "unexpected error prefix: {msg}"
        );

        // Pre-engine null-pointer failure reports exact operation prefix and clears prior error.
        assert_eq!(
            unsafe {
                sidereon_tle_batch_look_angles_at_instants(
                    pairs.as_ptr(),
                    pairs.len(),
                    ptr::null(),
                    &far_epoch,
                    1,
                    SidereonTleOpsMode::Improved as u32,
                    false,
                    &mut batch,
                )
            },
            SidereonStatus::NullPointer
        );
        let msg = read_last_message();
        assert!(
            msg.starts_with("sidereon_tle_batch_look_angles_at_instants:"),
            "unexpected error prefix: {msg}"
        );
        let mut info = std::mem::MaybeUninit::<SidereonEngineErrorInfo>::uninit();
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { info.assume_init() }.family,
            SidereonEngineErrorFamily::None
        );

        // Companion _with_validity entry still records its own operation name.
        assert_eq!(
            unsafe {
                sidereon_tle_batch_look_angles_at_instants_with_validity(
                    pairs.as_ptr(),
                    pairs.len(),
                    &station,
                    &far_epoch,
                    1,
                    SidereonTleOpsMode::Improved as u32,
                    false,
                    ptr::null(),
                    ptr::null_mut(),
                    &mut batch,
                )
            },
            SidereonStatus::Ut1OutsideCoverage
        );
        assert!(batch.is_null());
        let envelope = read_engine_payload();
        assert_eq!(
            envelope["operation"],
            "sidereon_tle_batch_look_angles_at_instants_with_validity"
        );
        let msg = read_last_message();
        assert!(
            msg.starts_with("sidereon_tle_batch_look_angles_at_instants_with_validity:"),
            "unexpected error prefix: {msg}"
        );
    }
}
