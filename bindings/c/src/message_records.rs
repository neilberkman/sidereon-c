//! Orbit and conjunction messages as JSON in both directions, and the numbers of
//! their parts.

use super::*;
use crate::cdm::{map_cdm_error, SidereonCdm};
use crate::covariance::SidereonCovarianceMatrix6;
use crate::engine_error::{
    engine_error_operation_boundary, oem_error_value, opm_error_value, record_engine_error,
    SidereonEngineErrorFamily,
};
use crate::geometry_source::write_list;
use crate::oem::SidereonOem;
use crate::opm::SidereonOpm;
use serde::{Deserialize, Serialize};
use sidereon_core::astro::cdm::{self as core_cdm, CdmKvn};
use sidereon_core::astro::opm as core_opm;

/// A value of a message in its JSON form and back.
trait Json<T>: Sized {
    fn of(value: &T) -> Self;
    fn back(self) -> T;
}

macro_rules! same_in_json {
    ($($ty:ty),+ $(,)?) => {$(
        impl Json<$ty> for $ty {
            fn of(value: &$ty) -> Self {
                value.clone()
            }
            fn back(self) -> $ty {
                self
            }
        }
    )+};
}

same_in_json!(
    f64,
    u32,
    u64,
    usize,
    String,
    [f64; 3],
    [f64; 6],
    [f64; 7],
    [f64; 8],
    [f64; 9],
    [f64; 15],
    [f64; 21],
    [Option<f64>; 3],
    ((f64, f64, f64), (f64, f64, f64)),
);

impl<T, J: Json<T>> Json<Option<T>> for Option<J> {
    fn of(value: &Option<T>) -> Self {
        value.as_ref().map(J::of)
    }
    fn back(self) -> Option<T> {
        self.map(J::back)
    }
}

impl<T, J: Json<T>> Json<Vec<T>> for Vec<J> {
    fn of(value: &Vec<T>) -> Self {
        value.iter().map(J::of).collect()
    }
    fn back(self) -> Vec<T> {
        self.into_iter().map(J::back).collect()
    }
}

/// An object that states none of its items.
fn empty_object<T: serde::de::DeserializeOwned>() -> T {
    serde_json::from_str("{}").expect("no item is required")
}

/// The JSON object of an engine structure. The keys are the names of its fields; the
/// ones after `lists` are lists, which may be left out when they are empty. The engine
/// structure is built field by field, so a field that is new there does not compile
/// until it is here.
macro_rules! json_object {
    ($name:ident, $core:path {
        $($(#[$meta:meta])* $field:ident: $ty:ty),* $(,)?
    } lists {
        $($list:ident: $list_ty:ty),* $(,)?
    } without {
        $($left:ident),* $(,)?
    }) => {
        #[derive(Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        struct $name {
            $($(#[$meta])* $field: $ty,)*
            $(#[serde(default)] $list: Vec<$list_ty>,)*
        }

        impl Json<$core> for $name {
            fn of(value: &$core) -> Self {
                Self {
                    $($field: Json::of(&value.$field),)*
                    $($list: Json::of(&value.$list),)*
                }
            }
            fn back(self) -> $core {
                $core {
                    $($field: self.$field.back(),)*
                    $($list: self.$list.back(),)*
                    $($left: Default::default(),)*
                }
            }
        }
    };
}

json_object!(OemCommentJson, core_oem::OemComment {
    position: usize,
    text: String,
} lists {} without {});

json_object!(OemMetadataJson, core_oem::OemMetadata {
    object_name: String,
    object_id: String,
    center_name: String,
    ref_frame: String,
    ref_frame_epoch: Option<String>,
    time_system: String,
    start_time: String,
    stop_time: String,
    useable_start_time: Option<String>,
    useable_stop_time: Option<String>,
    interpolation: Option<String>,
    interpolation_degree: Option<u32>,
} lists { comments: String } without {});

json_object!(OemStateJson, core_oem::OemState {
    epoch: String,
    position_km: [f64; 3],
    velocity_km_s: [f64; 3],
    acceleration_km_s2: Option<[f64; 3]>,
} lists {} without {});

json_object!(OemCovarianceJson, core_oem::OemCovariance {
    epoch: String,
    cov_ref_frame: Option<String>,
    lower_triangle: [f64; 21],
} lists {} without {});

json_object!(OemSegmentJson, core_oem::OemSegment {
    metadata: OemMetadataJson,
} lists {
    data_comments: OemCommentJson,
    states: OemStateJson,
    covariance_comments: OemCommentJson,
    covariances: OemCovarianceJson,
} without {});

json_object!(OemJson, Oem {
    ccsds_oem_vers: String,
    classification: Option<String>,
    creation_date: Option<String>,
    originator: Option<String>,
    message_id: Option<String>,
} lists { comments: String, segments: OemSegmentJson } without { skipped_states });

json_object!(OpmMetadataJson, core_opm::OpmMetadata {
    object_name: String,
    object_id: String,
    center_name: String,
    ref_frame: String,
    ref_frame_epoch: Option<String>,
    time_system: String,
} lists { comments: String } without {});

json_object!(OpmStateJson, core_opm::OpmState {
    epoch: String,
    position_km: [f64; 3],
    velocity_km_s: [f64; 3],
} lists { comments: String } without {});

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum OpmAnomalyJson {
    True(f64),
    Mean(f64),
}

impl Json<core_opm::OpmAnomaly> for OpmAnomalyJson {
    fn of(value: &core_opm::OpmAnomaly) -> Self {
        match *value {
            core_opm::OpmAnomaly::True(deg) => Self::True(deg),
            core_opm::OpmAnomaly::Mean(deg) => Self::Mean(deg),
        }
    }
    fn back(self) -> core_opm::OpmAnomaly {
        match self {
            Self::True(deg) => core_opm::OpmAnomaly::True(deg),
            Self::Mean(deg) => core_opm::OpmAnomaly::Mean(deg),
        }
    }
}

json_object!(OpmKeplerianJson, core_opm::OpmKeplerian {
    semi_major_axis_km: f64,
    eccentricity: f64,
    inclination_deg: f64,
    ra_of_asc_node_deg: f64,
    arg_of_pericenter_deg: f64,
    anomaly: OpmAnomalyJson,
    gm_km3_s2: f64,
} lists { comments: String } without {});

json_object!(OpmSpacecraftJson, core_opm::OpmSpacecraft {
    mass_kg: Option<f64>,
    solar_rad_area_m2: Option<f64>,
    solar_rad_coeff: Option<f64>,
    drag_area_m2: Option<f64>,
    drag_coeff: Option<f64>,
} lists { comments: String } without {});

json_object!(OpmCovarianceJson, core_opm::OpmCovariance {
    cov_ref_frame: Option<String>,
    lower_triangle: [f64; 21],
} lists { comments: String } without {});

json_object!(OpmManeuverJson, core_opm::OpmManeuver {
    epoch_ignition: String,
    duration_s: f64,
    delta_mass_kg: f64,
    ref_frame: String,
    dv_km_s: [f64; 3],
} lists { comments: String } without {});

json_object!(OpmUserDefinedJson, core_opm::OpmUserDefined {
    parameter: String,
    value: String,
} lists {} without {});

json_object!(OpmJson, core_opm::Opm {
    ccsds_opm_vers: String,
    classification: Option<String>,
    creation_date: Option<String>,
    originator: Option<String>,
    message_id: Option<String>,
    metadata: OpmMetadataJson,
    state: OpmStateJson,
    keplerian: Option<OpmKeplerianJson>,
    spacecraft: Option<OpmSpacecraftJson>,
    covariance: Option<OpmCovarianceJson>,
} lists {
    comments: String,
    maneuvers: OpmManeuverJson,
    user_defined: OpmUserDefinedJson,
    user_defined_comments: String,
} without {});

json_object!(CdmOdParametersJson, core_cdm::CdmOdParameters {
    time_lastob_start: Option<String>,
    time_lastob_end: Option<String>,
    recommended_od_span_d: Option<f64>,
    actual_od_span_d: Option<f64>,
    obs_available: Option<u64>,
    obs_used: Option<u64>,
    tracks_available: Option<u64>,
    tracks_used: Option<u64>,
    residuals_accepted_pct: Option<f64>,
    weighted_rms: Option<f64>,
} lists { comments: String } without {});

json_object!(CdmAdditionalParametersJson, core_cdm::CdmAdditionalParameters {
    area_pc_m2: Option<f64>,
    area_drg_m2: Option<f64>,
    area_srp_m2: Option<f64>,
    mass_kg: Option<f64>,
    cd_area_over_mass_m2_kg: Option<f64>,
    cr_area_over_mass_m2_kg: Option<f64>,
    thrust_acceleration_m_s2: Option<f64>,
    sedr_w_kg: Option<f64>,
} lists { comments: String } without {});

json_object!(CdmObjectJson, core_cdm::CdmObject {
    object_designator: Option<String>,
    catalog_name: Option<String>,
    object_name: Option<String>,
    international_designator: Option<String>,
    object_type: Option<String>,
    operator_contact_position: Option<String>,
    operator_organization: Option<String>,
    operator_phone: Option<String>,
    operator_email: Option<String>,
    ephemeris_name: Option<String>,
    covariance_method: Option<String>,
    maneuverable: Option<String>,
    orbit_center: Option<String>,
    ref_frame: Option<String>,
    gravity_model: Option<String>,
    atmospheric_model: Option<String>,
    n_body_perturbations: Option<String>,
    solar_rad_pressure: Option<String>,
    earth_tides: Option<String>,
    intrack_thrust: Option<String>,
    #[serde(default = "empty_object")]
    od_parameters: CdmOdParametersJson,
    #[serde(default = "empty_object")]
    additional_parameters: CdmAdditionalParametersJson,
    state: ((f64, f64, f64), (f64, f64, f64)),
    covariance_rtn: [f64; 6],
    velocity_covariance_rtn: Option<[f64; 15]>,
    drag_covariance_rtn: Option<[f64; 7]>,
    srp_covariance_rtn: Option<[f64; 8]>,
    thrust_covariance_rtn: Option<[f64; 9]>,
} lists {
    metadata_comments: String,
    state_comments: String,
    covariance_comments: String,
} without {});

json_object!(CdmJson, CdmKvn {
    ccsds_cdm_vers: Option<String>,
    creation_date: Option<String>,
    originator: Option<String>,
    message_for: Option<String>,
    message_id: Option<String>,
    tca: Option<String>,
    miss_distance_m: Option<f64>,
    relative_speed_m_s: Option<f64>,
    #[serde(default)]
    relative_position_rtn_m: [Option<f64>; 3],
    #[serde(default)]
    relative_velocity_rtn_m_s: [Option<f64>; 3],
    start_screen_period: Option<String>,
    stop_screen_period: Option<String>,
    screen_volume_frame: Option<String>,
    screen_volume_shape: Option<String>,
    #[serde(default)]
    screen_volume_m: [Option<f64>; 3],
    screen_entry_time: Option<String>,
    screen_exit_time: Option<String>,
    collision_probability: Option<f64>,
    collision_probability_method: Option<String>,
    hard_body_radius_m: Option<f64>,
    object1: CdmObjectJson,
    object2: CdmObjectJson,
} lists { comments: String, relative_comments: String } without {});

fn map_oem_error(fn_name: &str, error: core_oem::OemError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Oem,
        fn_name,
        oem_error_value(&error),
    );
    extra_invalid_arg(fn_name, error)
}

fn map_opm_error(fn_name: &str, error: core_opm::OpmError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Opm,
        fn_name,
        opm_error_value(&error),
    );
    extra_invalid_arg(fn_name, error)
}

fn message_text<T, J: Json<T> + Serialize>(
    fn_name: &str,
    message: &T,
) -> Result<String, SidereonStatus> {
    serde_json::to_string(&J::of(message)).map_err(|error| extra_invalid_arg(fn_name, error))
}

/// The message of a JSON text. A message that neither writer accepts is refused with the
/// error of the KVN writer.
unsafe fn message_from_json<'a, T, J: Json<T> + Deserialize<'a>, E>(
    fn_name: &str,
    data: *const u8,
    len: usize,
    kvn: impl FnOnce(&T) -> Result<String, E>,
    xml: impl FnOnce(&T) -> Result<String, E>,
    refused: impl FnOnce(&str, E) -> SidereonStatus,
) -> Result<T, SidereonStatus> {
    let text = ndm_text_from_utf8(data, len, fn_name)?;
    let message = serde_json::from_str::<J>(text)
        .map_err(|error| extra_invalid_arg(fn_name, format!("message JSON: {error}")))?
        .back();
    match kvn(&message) {
        Err(error) if xml(&message).is_err() => Err(refused(fn_name, error)),
        _ => Ok(message),
    }
}

/// Copy a complete CDM as a JSON object, UTF-8 without a terminator. Its keys are the
/// fields of the message with their units: the header, the relative state and the
/// screening volume, and `object1` and `object2` with metadata, orbit determination
/// (`od_parameters`), `additional_parameters`, `state` as `[[x, y, z], [vx, vy, vz]]` in
/// km and km/s, and covariances in m², m²/s and m²/s² as lower triangles in the order of
/// the message. An item that the message leaves out is null. The numbers keep every
/// digit. Variable-length output contract.
///
/// Safety: cdm is a live handle; out points to len writable bytes or is NULL when len is
/// 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_cdm_snapshot_json(
    cdm: *const SidereonCdm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_cdm_snapshot_json";
    clear_outputs!([out_written, out_required; out => len], [cdm]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let cdm = c_try!(require_ref(cdm, OP, "cdm"));
        let text = c_try!(message_text::<_, CdmJson>(OP, &cdm.inner));
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}

/// Make a CDM from the JSON object that sidereon_cdm_snapshot_json gives, or from own
/// values in that form. A key may be left out where the message has no such item, and a
/// list where it is empty. An unknown key, a missing item that every message has and a
/// message that can be written neither as KVN nor as XML are refused. Release the handle
/// with sidereon_cdm_free.
///
/// Safety: data points to len readable bytes; out_cdm points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_cdm_from_snapshot_json(
    data: *const u8,
    len: usize,
    out_cdm: *mut *mut SidereonCdm,
) -> SidereonStatus {
    const OP: &str = "sidereon_cdm_from_snapshot_json";
    clear_outputs!([out_cdm], [data => len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_cdm = c_try!(require_out(out_cdm, OP, "out_cdm"));
        let inner = c_try!(message_from_json::<_, CdmJson, _>(
            OP,
            data,
            len,
            core_cdm::encode_kvn,
            core_cdm::encode_xml,
            map_cdm_error
        ));
        write_boxed_handle(out_cdm, SidereonCdm { inner });
        SidereonStatus::Ok
    })
}

/// Copy a complete OEM as a JSON object, UTF-8 without a terminator. `segments` has for
/// each segment its `metadata`, `states`, `covariances` and comments, a covariance as the
/// 21 numbers of its lower triangle by rows. An item that the message leaves out is null.
/// The numbers keep every digit. The state lines that a reader skipped are not part of
/// it; sidereon_oem_skipped_state gives them. Variable-length output contract.
///
/// Safety: oem is a live handle; out points to len writable bytes or is NULL when len is
/// 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_oem_snapshot_json(
    oem: *const SidereonOem,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_oem_snapshot_json";
    clear_outputs!([out_written, out_required; out => len], [oem]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let oem = c_try!(require_ref(oem, OP, "oem"));
        let text = c_try!(message_text::<_, OemJson>(OP, &oem.inner));
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}

/// Make an OEM from the JSON object that sidereon_oem_snapshot_json gives, or from own
/// values in that form. A key may be left out where the message has no such item, and a
/// list where it is empty. An unknown key, a missing item that every message has and a
/// message that can be written neither as KVN nor as XML are refused. Release the handle
/// with sidereon_oem_free.
///
/// Safety: data points to len readable bytes; out_oem points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_oem_from_snapshot_json(
    data: *const u8,
    len: usize,
    out_oem: *mut *mut SidereonOem,
) -> SidereonStatus {
    const OP: &str = "sidereon_oem_from_snapshot_json";
    clear_outputs!([out_oem], [data => len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_oem = c_try!(require_out(out_oem, OP, "out_oem"));
        let inner = c_try!(message_from_json::<_, OemJson, _>(
            OP,
            data,
            len,
            core_oem::encode_kvn,
            core_oem::encode_xml,
            map_oem_error
        ));
        write_boxed_handle(out_oem, SidereonOem { inner });
        SidereonStatus::Ok
    })
}

/// Copy a complete OPM as a JSON object, UTF-8 without a terminator: `metadata`, `state`,
/// `keplerian` with `anomaly` as `{"true": deg}` or `{"mean": deg}`, `spacecraft`,
/// `covariance` with the 21 numbers of its lower triangle by rows, `maneuvers` and
/// `user_defined`. An item that the message leaves out is null. The numbers keep every
/// digit. Variable-length output contract.
///
/// Safety: opm is a live handle; out points to len writable bytes or is NULL when len is
/// 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_opm_snapshot_json(
    opm: *const SidereonOpm,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_opm_snapshot_json";
    clear_outputs!([out_written, out_required; out => len], [opm]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let opm = c_try!(require_ref(opm, OP, "opm"));
        let text = c_try!(message_text::<_, OpmJson>(OP, &opm.inner));
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}

/// Make an OPM from the JSON object that sidereon_opm_snapshot_json gives, or from own
/// values in that form. A key may be left out where the message has no such item, and a
/// list where it is empty. An unknown key, a missing item that every message has and a
/// message that can be written neither as KVN nor as XML are refused. Release the handle
/// with sidereon_opm_free.
///
/// Safety: data points to len readable bytes; out_opm points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_opm_from_snapshot_json(
    data: *const u8,
    len: usize,
    out_opm: *mut *mut SidereonOpm,
) -> SidereonStatus {
    const OP: &str = "sidereon_opm_from_snapshot_json";
    clear_outputs!([out_opm], [data => len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_opm = c_try!(require_out(out_opm, OP, "out_opm"));
        let inner = c_try!(message_from_json::<_, OpmJson, _>(
            OP,
            data,
            len,
            core_opm::encode_kvn,
            core_opm::encode_xml,
            map_opm_error
        ));
        write_boxed_handle(out_opm, SidereonOpm { inner });
        SidereonStatus::Ok
    })
}

/// The state of the second object against the first in a CDM. A number that the message
/// leaves out is NaN.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonCdmRelativeState {
    /// Distance at the closest approach, metres.
    pub miss_distance_m: f64,
    /// Relative speed at the closest approach, m/s.
    pub relative_speed_m_s: f64,
    /// Relative position, radial, transverse and normal to the first object, metres.
    pub position_rtn_m: [f64; 3],
    /// Relative velocity, radial, transverse and normal to the first object, m/s.
    pub velocity_rtn_m_s: [f64; 3],
}

/// Read the relative state of a CDM.
///
/// Safety: cdm is a live handle; out points to a SidereonCdmRelativeState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_cdm_relative_state(
    cdm: *const SidereonCdm,
    out: *mut SidereonCdmRelativeState,
) -> SidereonStatus {
    const OP: &str = "sidereon_cdm_relative_state";
    clear_outputs!([out], [cdm]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let cdm = &c_try!(require_ref(cdm, OP, "cdm")).inner;
        let number = |value: Option<f64>| value.unwrap_or(f64::NAN);
        *out = SidereonCdmRelativeState {
            miss_distance_m: number(cdm.miss_distance_m),
            relative_speed_m_s: number(cdm.relative_speed_m_s),
            position_rtn_m: cdm.relative_position_rtn_m.map(number),
            velocity_rtn_m_s: cdm.relative_velocity_rtn_m_s.map(number),
        };
        SidereonStatus::Ok
    })
}

/// One state of an orbit message, in the frame and time system of its metadata.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonOrbitMessageState {
    /// Position, km.
    pub position_km: [f64; 3],
    /// Velocity, km/s.
    pub velocity_km_s: [f64; 3],
    /// Whether the message states an acceleration.
    pub has_acceleration: bool,
    /// Acceleration, km/s². Zeros without one.
    pub acceleration_km_s2: [f64; 3],
}

unsafe fn oem_segment<'a>(
    fn_name: &str,
    oem: *const SidereonOem,
    segment_index: usize,
) -> Result<&'a core_oem::OemSegment, SidereonStatus> {
    let oem = require_ref(oem, fn_name, "oem")?;
    oem.inner.segments.get(segment_index).ok_or_else(|| {
        extra_invalid_arg(
            fn_name,
            format!("segment_index {segment_index} out of range"),
        )
    })
}

/// Copy the states of a segment. Variable-length output contract.
///
/// Safety: oem is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_oem_segment_states(
    oem: *const SidereonOem,
    segment_index: usize,
    out: *mut SidereonOrbitMessageState,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_oem_segment_states";
    clear_outputs!([out_written, out_required; out => len], [oem]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let segment = c_try!(oem_segment(OP, oem, segment_index));
        let states: Vec<_> = segment
            .states
            .iter()
            .map(|state| SidereonOrbitMessageState {
                position_km: state.position_km,
                velocity_km_s: state.velocity_km_s,
                has_acceleration: state.acceleration_km_s2.is_some(),
                acceleration_km_s2: state.acceleration_km_s2.unwrap_or_default(),
            })
            .collect();
        write_list(OP, &states, out, len, out_written, out_required)
    })
}

/// Copy the covariances of a segment, each as a symmetric matrix in km², km²/s and
/// km²/s². The numbers are those of the message, which can fall short of a positive
/// semidefinite matrix by their rounding; sidereon_covariance6_validate checks one.
/// Variable-length output contract.
///
/// Safety: oem is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_oem_segment_covariances(
    oem: *const SidereonOem,
    segment_index: usize,
    out: *mut SidereonCovarianceMatrix6,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_oem_segment_covariances";
    clear_outputs!([out_written, out_required; out => len], [oem]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let segment = c_try!(oem_segment(OP, oem, segment_index));
        let covariances: Vec<_> = segment
            .covariances
            .iter()
            .map(|covariance| covariance_to_c(&covariance.lower_triangle))
            .collect();
        write_list(OP, &covariances, out, len, out_written, out_required)
    })
}

fn covariance_to_c(lower_triangle: &[f64; 21]) -> SidereonCovarianceMatrix6 {
    let mut values = [[0.0; 6]; 6];
    let places = (0..6).flat_map(|row| (0..=row).map(move |column| (row, column)));
    for ((row, column), value) in places.zip(lower_triangle) {
        values[row][column] = *value;
        values[column][row] = *value;
    }
    SidereonCovarianceMatrix6 { values }
}

/// Read the state of an OPM. It has no acceleration.
///
/// Safety: opm is a live handle; out points to a SidereonOrbitMessageState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_opm_state(
    opm: *const SidereonOpm,
    out: *mut SidereonOrbitMessageState,
) -> SidereonStatus {
    const OP: &str = "sidereon_opm_state";
    clear_outputs!([out], [opm]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let state = &c_try!(require_ref(opm, OP, "opm")).inner.state;
        *out = SidereonOrbitMessageState {
            position_km: state.position_km,
            velocity_km_s: state.velocity_km_s,
            has_acceleration: false,
            acceleration_km_s2: [0.0; 3],
        };
        SidereonStatus::Ok
    })
}

/// Read the covariance of an OPM as a symmetric matrix in km², km²/s and km²/s², with the
/// numbers of the message as in sidereon_oem_segment_covariances. *out_present is false, and the matrix zero, where the message has none.
///
/// Safety: opm is a live handle; out and out_present point to disjoint storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_opm_covariance(
    opm: *const SidereonOpm,
    out_present: *mut bool,
    out: *mut SidereonCovarianceMatrix6,
) -> SidereonStatus {
    const OP: &str = "sidereon_opm_covariance";
    clear_outputs!([out_present, out], [opm]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_present = c_try!(require_out(out_present, OP, "out_present"));
        let out = c_try!(require_out(out, OP, "out"));
        let opm = c_try!(require_ref(opm, OP, "opm"));
        if let Some(covariance) = &opm.inner.covariance {
            *out = covariance_to_c(&covariance.lower_triangle);
            *out_present = true;
        }
        SidereonStatus::Ok
    })
}
