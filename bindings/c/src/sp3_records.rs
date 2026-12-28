//! Parts of precise products: the header, comments and clock records of an SP3
//! product, its samples for positioning and with velocity, the comparison with a
//! reference series, continuity of samples outside a product, the splices of a
//! merge that a window rests on, and the epochs and records of a stored product.

use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use crate::geometry_source::write_list;
use crate::orbit_fit::SidereonPreciseEphemerisStateSample;
use crate::rinex_clock::instant_to_clock_epoch;
use crate::sp3::{
    continuity_options_with_orbit_tolerance_from_c, continuity_report_json, copy_json_value_to_c,
    interpolation_options_from_c, map_continuity_options_error, map_sp3_argument_error,
    merge_continuity_violation_json, sp3_accuracy_value_to_c, sp3_operation_boundary,
};
use sidereon_core::ephemeris::{
    assess_continuity, compare_position_series, EpochWindow, MergeContinuityViolation,
    PreciseStoreEpochError, ReferenceState, Sp3ClockRecord, Sp3DataType, Sp3Version,
};

/// Version letter of an SP3 file.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSp3Version {
    A = 0,
    B = 1,
    C = 2,
    D = 3,
}

/// Records an SP3 file has.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSp3DataType {
    /// Positions and clocks.
    Position = 0,
    /// Velocities and clock rates as well.
    Velocity = 1,
}

/// Text field of an SP3 header.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSp3HeaderText {
    /// Data used, as `ORBIT`. Optional.
    DataUsed = 0,
    /// Coordinate system, as `IGS14`.
    CoordinateSystem = 1,
    /// Orbit type, as `FIT`.
    OrbitType = 2,
    /// Agency.
    Agency = 3,
    /// File type, as `M`. Optional.
    FileType = 4,
    /// Time system as the file names it, as `GPS`.
    TimeSystem = 5,
}

/// Numbers of an SP3 header. The texts are read with sidereon_sp3_header_text,
/// the satellites with sidereon_sp3_header_satellites.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSp3Header {
    /// SidereonSp3Version value.
    pub version: u32,
    /// SidereonSp3DataType value.
    pub data_type: u32,
    /// Number of epochs read.
    pub num_epochs: u64,
    /// Week of the first epoch in the time system of the file.
    pub gnss_week: u32,
    /// Seconds of week of the first epoch.
    pub seconds_of_week: f64,
    /// Nominal spacing of the epochs, seconds.
    pub epoch_interval_s: f64,
    /// Whole modified Julian date of the first epoch.
    pub mjd: u32,
    /// Fraction of the day of the first epoch.
    pub mjd_fraction: f64,
    /// SidereonTimeScale value of the epochs.
    pub time_scale: u32,
    /// Whether pos_vel_base is present.
    pub has_pos_vel_base: bool,
    /// Base of the position and velocity accuracies, mm and 0.0001 mm/s.
    pub pos_vel_base: f64,
    /// Whether clock_rate_base is present.
    pub has_clock_rate_base: bool,
    /// Base of the clock and clock rate accuracies, ps and 0.0001 ps/s.
    pub clock_rate_base: f64,
}

/// One satellite of the list in an SP3 header.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSp3HeaderSatellite {
    /// Satellite token.
    pub satellite: SidereonSatelliteToken,
    /// Whether the header states an accuracy exponent for it.
    pub has_accuracy_code: bool,
    /// Accuracy exponent as the header has it; 0 is unknown.
    pub accuracy_code: u16,
}

/// The clock of a satellite at an epoch where the product has no position of it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSp3ClockRecord {
    /// Satellite token.
    pub satellite: SidereonSatelliteToken,
    /// Clock offset, seconds.
    pub clock_s: f64,
    /// Clock offset as the file has it, microseconds.
    pub clock_us: f64,
    /// Whether velocity_m_s is present.
    pub has_velocity_m_s: bool,
    /// Earth-fixed velocity, metres per second.
    pub velocity_m_s: [f64; 3],
    /// Whether clock_rate_s_s is present.
    pub has_clock_rate_s_s: bool,
    /// Clock rate, seconds per second.
    pub clock_rate_s_s: f64,
    /// Whether clock_rate_raw is present.
    pub has_clock_rate_raw: bool,
    /// Clock rate as the file has it, 0.0001 microseconds per second.
    pub clock_rate_raw: f64,
    /// Whether the record marks a clock event.
    pub clock_event: bool,
    /// Whether the record marks its clock as predicted.
    pub clock_predicted: bool,
    /// Whether the record marks a maneuver.
    pub maneuver: bool,
    /// Whether the record marks its orbit as predicted.
    pub orbit_predicted: bool,
}

/// One state to compare a source with.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonReferenceState {
    /// Epoch, seconds since J2000 in the time scale of the source.
    pub query_j2000_s: f64,
    /// Earth-fixed position, metres.
    pub position_ecef_m: [f64; 3],
    /// Whether clock_s is present.
    pub has_clock_s: bool,
    /// Clock offset, seconds.
    pub clock_s: f64,
}

/// Difference of a source from one reference state.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonInterpolationDivergence {
    /// Epoch, seconds since J2000 in the time scale of the source.
    pub query_j2000_s: f64,
    /// Position of the source, metres.
    pub interpolated_position_m: [f64; 3],
    /// Position of the reference, metres.
    pub reference_position_m: [f64; 3],
    /// Source less reference, metres.
    pub position_diff_m: [f64; 3],
    /// Length of position_diff_m, metres.
    pub position_norm_m: f64,
    /// Whether interpolated_clock_s is present.
    pub has_interpolated_clock_s: bool,
    /// Clock of the source, seconds.
    pub interpolated_clock_s: f64,
    /// Whether reference_clock_s is present.
    pub has_reference_clock_s: bool,
    /// Clock of the reference, seconds.
    pub reference_clock_s: f64,
    /// Whether clock_diff_s is present, which takes both clocks.
    pub has_clock_diff_s: bool,
    /// Clock of the source less that of the reference, seconds.
    pub clock_diff_s: f64,
}

/// Summary of the differences of a source from a reference series.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonInterpolationComparison {
    /// Largest position difference, metres.
    pub max_position_norm_m: f64,
    /// Root mean square of the position differences, metres.
    pub rms_position_norm_m: f64,
    /// Whether max_abs_clock_diff_s is present: some epoch has both clocks.
    pub has_max_abs_clock_diff_s: bool,
    /// Largest clock difference, seconds.
    pub max_abs_clock_diff_s: f64,
}

/// What a stored product has of one satellite at one of its epochs.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPreciseStoreRecord {
    /// Place of the epoch in the list of
    /// sidereon_precise_interpolant_artifact_product_epochs.
    pub epoch_index: usize,
    /// Whether position_ecef_m is present.
    pub has_position_ecef_m: bool,
    /// Earth-fixed position, metres.
    pub position_ecef_m: [f64; 3],
    /// Whether clock_s is present.
    pub has_clock_s: bool,
    /// Clock offset, seconds.
    pub clock_s: f64,
    /// Whether the product marks a clock event at the epoch.
    pub clock_event: bool,
}

fn clock_record_to_c(
    satellite: GnssSatelliteId,
    record: &Sp3ClockRecord,
) -> SidereonSp3ClockRecord {
    SidereonSp3ClockRecord {
        satellite: satellite_token(satellite),
        clock_s: record.clock_s,
        clock_us: record.clock_us,
        has_velocity_m_s: record.velocity.is_some(),
        velocity_m_s: record
            .velocity
            .map_or([0.0; 3], |velocity| velocity.as_array()),
        has_clock_rate_s_s: record.clock_rate_s_s.is_some(),
        clock_rate_s_s: record.clock_rate_s_s.unwrap_or(0.0),
        has_clock_rate_raw: record.clock_rate_raw.is_some(),
        clock_rate_raw: record.clock_rate_raw.unwrap_or(0.0),
        clock_event: record.flags.clock_event,
        clock_predicted: record.flags.clock_predicted,
        maneuver: record.flags.maneuver,
        orbit_predicted: record.flags.orbit_predicted,
    }
}

fn map_store_epoch_error(fn_name: &str, error: PreciseStoreEpochError) -> SidereonStatus {
    let value = match &error {
        PreciseStoreEpochError::NoProductEpochs { version } => {
            serde_json::json!({"kind": "no_product_epochs", "version": version})
        }
        PreciseStoreEpochError::UnknownLabel { index } => {
            serde_json::json!({"kind": "unknown_label", "index": index})
        }
        PreciseStoreEpochError::UnknownSatellite(satellite) => {
            serde_json::json!({"kind": "unknown_satellite", "satellite": satellite.to_string()})
        }
        _ => serde_json::json!({"kind": "other"}),
    };
    record_engine_error(
        SidereonEngineErrorFamily::PreciseInterpolant,
        fn_name,
        value,
    );
    extra_invalid_arg(fn_name, error)
}

/// Write the numbers of the header of an SP3 product.
///
/// Safety: sp3 must be a live handle and out_header must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_header(
    sp3: *const SidereonSp3,
    out_header: *mut SidereonSp3Header,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_header";
    clear_outputs!([out_header], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_header, OP, "out_header"));
        let handle = c_try!(require_ref(sp3, OP, "sp3"));
        *out = header_to_c(&handle.inner.header);
        SidereonStatus::Ok
    })
}

fn header_to_c(header: &sidereon_core::ephemeris::Sp3Header) -> SidereonSp3Header {
    SidereonSp3Header {
        version: match header.version {
            Sp3Version::A => SidereonSp3Version::A,
            Sp3Version::B => SidereonSp3Version::B,
            Sp3Version::C => SidereonSp3Version::C,
            Sp3Version::D => SidereonSp3Version::D,
        } as u32,
        data_type: match header.data_type {
            Sp3DataType::Position => SidereonSp3DataType::Position,
            Sp3DataType::Velocity => SidereonSp3DataType::Velocity,
        } as u32,
        num_epochs: header.num_epochs,
        gnss_week: header.gnss_week,
        seconds_of_week: header.seconds_of_week,
        epoch_interval_s: header.epoch_interval_s,
        mjd: header.mjd,
        mjd_fraction: header.mjd_fraction,
        time_scale: time_scale_to_c_code(header.time_scale),
        has_pos_vel_base: header.pos_vel_base.is_some(),
        pos_vel_base: header.pos_vel_base.unwrap_or(0.0),
        has_clock_rate_base: header.clock_rate_base.is_some(),
        clock_rate_base: header.clock_rate_base.unwrap_or(0.0),
    }
}

/// Copy a text of the header of an SP3 product. field is a SidereonSp3HeaderText
/// value; *out_present is false for an optional field that the file leaves blank.
/// The text uses the variable-length byte contract and is not null-terminated.
///
/// Safety: sp3 must be a live handle; out_present must be writable; out must
/// point to out_len bytes or be NULL when out_len is 0; out_written and
/// out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_header_text(
    sp3: *const SidereonSp3,
    field: u32,
    out_present: *mut bool,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_header_text";
    clear_outputs!([out_present, out_written, out_required; out => out_len], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let present = c_try!(require_out(out_present, OP, "out_present"));
        let header = &c_try!(require_ref(sp3, OP, "sp3")).inner.header;
        use SidereonSp3HeaderText as Text;
        let text = match field {
            v if v == Text::DataUsed as u32 => header.data_used.as_deref(),
            v if v == Text::CoordinateSystem as u32 => Some(header.coordinate_system.as_str()),
            v if v == Text::OrbitType as u32 => Some(header.orbit_type.as_str()),
            v if v == Text::Agency as u32 => Some(header.agency.as_str()),
            v if v == Text::FileType as u32 => header.file_type.as_deref(),
            v if v == Text::TimeSystem as u32 => Some(header.time_system.label()),
            _ => {
                return extra_invalid_arg(
                    OP,
                    format!("field {field} is no SidereonSp3HeaderText value"),
                )
            }
        };
        let bytes = text.unwrap_or_default().as_bytes();
        let status = write_list(OP, bytes, out, out_len, out_written, out_required);
        *present = text.is_some() && status == SidereonStatus::Ok;
        status
    })
}

/// Copy the satellites that the header of an SP3 product lists, in its order.
///
/// Safety: sp3 must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_header_satellites(
    sp3: *const SidereonSp3,
    out: *mut SidereonSp3HeaderSatellite,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_header_satellites";
    clear_outputs!([out_written, out_required; out => len], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(sp3, OP, "sp3"));
        let values: Vec<SidereonSp3HeaderSatellite> = {
            let header = &handle.inner.header;
            header
                .satellites
                .iter()
                .enumerate()
                .map(|(index, &satellite)| {
                    let code = header.satellite_accuracy_codes.get(index);
                    SidereonSp3HeaderSatellite {
                        satellite: satellite_token(satellite),
                        has_accuracy_code: code.is_some(),
                        accuracy_code: code.copied().unwrap_or(0),
                    }
                })
                .collect()
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Write how many comments an SP3 product has. Blank comment lines are not counted.
///
/// Safety: sp3 must be a live handle and out_count must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_comment_count(
    sp3: *const SidereonSp3,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_comment_count";
    clear_outputs!([out_count], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        let handle = c_try!(require_ref(sp3, OP, "sp3"));
        *out = handle.inner.comments.len();
        SidereonStatus::Ok
    })
}

/// Copy one comment of an SP3 product without its line marker, by the
/// variable-length byte contract and not null-terminated.
///
/// Safety: sp3 must be a live handle; out must point to out_len bytes or be NULL
/// when out_len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_comment(
    sp3: *const SidereonSp3,
    index: usize,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_comment";
    clear_outputs!([out_written, out_required; out => out_len], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let comments = &c_try!(require_ref(sp3, OP, "sp3")).inner.comments;
        let Some(comment) = comments.get(index) else {
            return extra_invalid_arg(
                OP,
                format!("index {index} is past the {} comments", comments.len()),
            );
        };
        write_list(
            OP,
            comment.as_bytes(),
            out,
            out_len,
            out_written,
            out_required,
        )
    })
}

/// Write how many records of an SP3 file were left out because their satellite is not
/// known to Sidereon.
///
/// Safety: sp3 must be a live handle and out_count must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_skipped_records(
    sp3: *const SidereonSp3,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_skipped_records";
    clear_outputs!([out_count], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        let handle = c_try!(require_ref(sp3, OP, "sp3"));
        *out = handle.inner.skipped_records;
        SidereonStatus::Ok
    })
}

/// Write the clock of a satellite at an epoch where the product has no position
/// of it. A satellite that has a position at the epoch, or no record at all, is
/// refused; its clock is read with sidereon_sp3_state.
///
/// Safety: sp3 must be a live handle; sat_id must be a null-terminated satellite
/// token; out_record must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_clock_record(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    epoch_index: usize,
    out_record: *mut SidereonSp3ClockRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_clock_record";
    clear_outputs!(
        [out_record],
        [sp3],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    sp3_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_record, OP, "out_record"));
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        let satellite = c_try!(parse_satellite_token(OP, sat_id));
        let record = c_try!(sp3
            .inner
            .clock_record(satellite, epoch_index)
            .map_err(|error| map_sp3_argument_error(OP, error)));
        *out = clock_record_to_c(satellite, &record);
        SidereonStatus::Ok
    })
}

/// Copy the clocks of all satellites that have one but no position at an epoch, in
/// ascending order of the satellites.
///
/// Safety: sp3 must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_clock_records_at(
    sp3: *const SidereonSp3,
    epoch_index: usize,
    out: *mut SidereonSp3ClockRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_clock_records_at";
    clear_outputs!([out_written, out_required; out => len], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(sp3, OP, "sp3"));
        let values: Vec<SidereonSp3ClockRecord> = c_try!(handle
            .inner
            .clock_records_at(epoch_index)
            .map_err(|error| map_sp3_argument_error(OP, error)))
        .iter()
        .map(|(&satellite, record)| clock_record_to_c(satellite, record))
        .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the accuracies of a product for a position solve: the entries belong to
/// those of sidereon_sp3_precise_ephemeris_samples_v2 at the same places. They are
/// the variances that a solve over the product takes; an accuracy the file leaves
/// blank is unknown, and an exponent of zero or less gives zero.
///
/// Safety: sp3 must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_positioning_accuracy_samples(
    sp3: *const SidereonSp3,
    out: *mut SidereonPreciseEphemerisAccuracySampleV2,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_positioning_accuracy_samples";
    clear_outputs!([out_written, out_required; out => len], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(sp3, OP, "sp3"));
        let values: Vec<SidereonPreciseEphemerisAccuracySampleV2> = handle
            .inner
            .precise_ephemeris_positioning_accuracy_samples()
            .into_iter()
            .map(|sample| SidereonPreciseEphemerisAccuracySampleV2 {
                sat: satellite_token(sample.sat),
                epoch: instant_to_clock_epoch(&sample.epoch),
                position_variance_m2: sample.position_variance_m2.map(sp3_accuracy_value_to_c),
                clock_variance_m2: sp3_accuracy_value_to_c(sample.clock_variance_m2),
            })
            .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the positions and velocities of an SP3 product, which the orbit fits take.
/// A product without velocity records gives none.
///
/// Safety: sp3 must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_state_samples(
    sp3: *const SidereonSp3,
    out: *mut SidereonPreciseEphemerisStateSample,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_state_samples";
    clear_outputs!([out_written, out_required; out => len], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(sp3, OP, "sp3"));
        let values: Vec<SidereonPreciseEphemerisStateSample> = {
            let samples = handle.inner.precise_ephemeris_state_samples();
            let mut rows = Vec::with_capacity(samples.len());
            for sample in &samples {
                let Some(epoch_j2000_s) = instant_to_j2000_seconds(&sample.epoch) else {
                    return extra_invalid_arg(OP, "an epoch has no seconds since J2000");
                };
                rows.push(SidereonPreciseEphemerisStateSample {
                    sat: satellite_token(sample.sat),
                    time_scale: time_scale_to_c_code(sample.epoch.scale),
                    epoch_j2000_s,
                    position_ecef_m: sample.position_ecef_m,
                    velocity_ecef_m_s: sample.velocity_ecef_m_s,
                    has_clock_s: sample.clock_s.is_some(),
                    clock_s: sample.clock_s.unwrap_or(0.0),
                    has_clock_rate_s_s: sample.clock_rate_s_s.is_some(),
                    clock_rate_s_s: sample.clock_rate_s_s.unwrap_or(0.0),
                    clock_event: sample.clock_event,
                });
            }
            rows
        };
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Convert an Earth-fixed state sample to an inertial state (GCRF) with the Earth
/// orientation of its time scales and polar motion. The velocity takes the
/// rotation of the Earth into account, and the epoch of the state is TDB.
///
/// Safety: sample must point to a SidereonOrientedPreciseEphemerisStateSample;
/// out_state must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_ecef_state_to_eci(
    sample: *const crate::orbit_fit::SidereonOrientedPreciseEphemerisStateSample,
    out_state: *mut SidereonCartesianState,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_ecef_state_to_eci";
    clear_outputs!([out_state], [sample]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_state, OP, "out_state"));
        c_try!(require_ref(sample, OP, "sample"));
        let samples = c_try!(crate::orbit_fit::oriented_state_samples_from_c(
            OP, sample, 1
        ));
        let state = c_try!(sidereon_core::ephemeris::sp3_ecef_state_to_eci(
            &samples[0].sample,
            &samples[0].orientation
        )
        .map_err(|error| map_frame_transform_error(OP, error)));
        *out = SidereonCartesianState {
            epoch_s: state.epoch_tdb_seconds,
            position_km: state.position_array(),
            velocity_km_s: state.velocity_array(),
        };
        SidereonStatus::Ok
    })
}

/// Compare the states of a satellite in any source with a reference series. out
/// takes one entry per reference state, in their order, and out_summary the
/// largest and mean differences. An empty series is refused. A reference epoch before the
/// first or after the last record of the satellite ends the call with
/// SIDEREON_STATUS_SOLVE, unless the source extrapolates, as after
/// sidereon_sp3_set_extrapolation.
///
/// Safety: source must reference a live source; sat_id must be a null-terminated
/// satellite token; reference must point to reference_count entries;
/// out_summary must be writable; out must point to len entries or be NULL when
/// len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_compare_position_series_with_source(
    source: *const SidereonEphemerisSourceRef,
    sat_id: *const c_char,
    reference: *const SidereonReferenceState,
    reference_count: usize,
    out_summary: *mut SidereonInterpolationComparison,
    out: *mut SidereonInterpolationDivergence,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_compare_position_series_with_source";
    clear_outputs!(
        [out_summary, out_written, out_required; out => len],
        [source, reference => reference_count],
        [
            crate::source_ranges(source),
            crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])
        ]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let summary = c_try!(require_out(out_summary, OP, "out_summary"));
        let satellite = c_try!(parse_satellite_token(OP, sat_id));
        let states: Vec<ReferenceState> = c_try!(require_filled_slice(
            reference,
            reference_count,
            OP,
            "reference"
        ))
        .iter()
        .map(|state| ReferenceState {
            query_j2000_s: state.query_j2000_s,
            position_ecef_m: state.position_ecef_m,
            clock_s: state.has_clock_s.then_some(state.clock_s),
        })
        .collect();
        let comparison = c_try!(crate::ephemeris_source::with_source(OP, source, |any| {
            Ok(compare_position_series(
                any.observable(),
                satellite,
                &states,
            ))
        }));
        let comparison = c_try!(comparison.map_err(|error| map_observables_error(OP, error)));
        let rows: Vec<_> = comparison
            .per_epoch
            .iter()
            .map(|row| SidereonInterpolationDivergence {
                query_j2000_s: row.query_j2000_s,
                interpolated_position_m: row.interpolated_position_m,
                reference_position_m: row.reference_position_m,
                position_diff_m: row.position_diff_m,
                position_norm_m: row.position_norm_m,
                has_interpolated_clock_s: row.interpolated_clock_s.is_some(),
                interpolated_clock_s: row.interpolated_clock_s.unwrap_or(0.0),
                has_reference_clock_s: row.reference_clock_s.is_some(),
                reference_clock_s: row.reference_clock_s.unwrap_or(0.0),
                has_clock_diff_s: row.clock_diff_s.is_some(),
                clock_diff_s: row.clock_diff_s.unwrap_or(0.0),
            })
            .collect();
        let status = write_list(OP, &rows, out, len, out_written, out_required);
        if status != SidereonStatus::Ok {
            return status;
        }
        *summary = SidereonInterpolationComparison {
            max_position_norm_m: comparison.max_position_norm_m,
            rms_position_norm_m: comparison.rms_position_norm_m,
            has_max_abs_clock_diff_s: comparison.max_abs_clock_diff_s.is_some(),
            max_abs_clock_diff_s: comparison.max_abs_clock_diff_s.unwrap_or(0.0),
        };
        SidereonStatus::Ok
    })
}

/// Sample any source at every step of a regular time grid, for each satellite. A
/// satellite without a state at an epoch gives a row with the status
/// SIDEREON_EPHEMERIS_SAMPLE_STATUS_GAP. More than max_rows rows are refused; 0
/// takes the limit of the engine. An empty list of satellites is refused.
///
/// Safety: source must reference a live source; satellites must point to
/// satellite_count null-terminated tokens; out must point to len entries or be
/// NULL when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_ephemeris_sample_with_source(
    source: *const SidereonEphemerisSourceRef,
    satellites: *const *const c_char,
    satellite_count: usize,
    start_j2000_s: f64,
    stop_j2000_s: f64,
    step_s: f64,
    max_rows: u64,
    out: *mut SidereonEphemerisSampleRow,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_sample_with_source";
    clear_outputs!(
        [out_written, out_required; out => len],
        [source, satellites => satellite_count],
        [crate::source_ranges(source)]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let tokens = c_try!(require_filled_slice(
            satellites,
            satellite_count,
            OP,
            "satellites"
        ));
        let mut parsed = Vec::with_capacity(tokens.len());
        for &token in tokens {
            parsed.push(c_try!(parse_satellite_token(OP, token)));
        }
        let rows = c_try!(crate::ephemeris_source::with_source(OP, source, |any| {
            let source = any.observable();
            Ok(if max_rows == 0 {
                ephemeris_sample(source, &parsed, start_j2000_s, stop_j2000_s, step_s)
            } else {
                sidereon_core::ephemeris::sample_with_limit(
                    source,
                    &parsed,
                    start_j2000_s,
                    stop_j2000_s,
                    step_s,
                    max_rows,
                )
            })
        }));
        let rows = c_try!(rows.map_err(|error| map_observables_error(OP, error)));
        let rows: Vec<_> = rows.iter().map(ephemeris_sample_row_to_c).collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Check samples that are not in an SP3 product for jumps, gaps and wrong epochs.
/// The result is the object that sidereon_sp3_continuity_report_json has, by the
/// same rules; the samples may be in any order. orbit_tolerance NULL takes the
/// defaults; otherwise options->residual_tolerance_enabled has to be 2. An empty
/// list of samples is refused.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: samples must point to count entries; options must point to an
/// initialized SidereonSp3ContinuityOptions; orbit_tolerance must be NULL or
/// point to an initialized SidereonSp3OrbitResidualTolerance; out must point to
/// out_len bytes or be NULL when out_len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_check_sample_continuity_json(
    samples: *const SidereonPreciseEphemerisSampleV2,
    count: usize,
    options: *const crate::sp3::SidereonSp3ContinuityOptions,
    orbit_tolerance: *const crate::sp3::SidereonSp3OrbitResidualTolerance,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_check_sample_continuity_json";
    clear_outputs!(
        [out_written, out_required; out => out_len],
        [samples => count, options, orbit_tolerance]
    );
    sp3_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let rows = c_try!(require_filled_slice(samples, count, OP, "samples"));
        let mut parsed = Vec::with_capacity(rows.len());
        for row in rows {
            parsed.push(c_try!(crate::precise::precise_sample_from_c_v2(OP, row)));
        }
        let options = c_try!(continuity_options_with_orbit_tolerance_from_c(
            OP,
            options,
            orbit_tolerance
        ));
        let assessment = c_try!(assess_continuity(&parsed, &options)
            .map_err(|error| map_continuity_options_error(OP, error)));
        c_try!(copy_json_value_to_c(
            OP,
            &continuity_report_json(&assessment),
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// The violations of a merge that `select` picks, as a JSON array, or null when the
/// merge did not check continuity.
#[allow(clippy::too_many_arguments)]
unsafe fn influencing_json(
    fn_name: &str,
    report: *const SidereonSp3MergeReport,
    [from_j2000_s, through_j2000_s]: [f64; 2],
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
    select: impl for<'a> FnOnce(
        &'a SidereonSp3MergeReport,
        EpochWindow,
    ) -> Option<Vec<&'a MergeContinuityViolation>>,
) -> SidereonStatus {
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let report = c_try!(require_ref(report, fn_name, "report"));
        let window = c_try!(EpochWindow::new(from_j2000_s, through_j2000_s)
            .map_err(|error| map_sp3_argument_error(fn_name, error)));
        let value = select(report, window).map_or(serde_json::Value::Null, |violations| {
            violations
                .into_iter()
                .map(merge_continuity_violation_json)
                .collect()
        });
        c_try!(copy_json_value_to_c(
            fn_name,
            &value,
            out,
            out_len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy the changes of source in a merged product
/// that the interpolations of an evaluation window rest on, as a JSON array of
/// the splice objects of sidereon_sp3_continuity_verdict_json, or null when the
/// merge did not check continuity. A window that ends before it starts is refused.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: report must be a live handle; out must point to out_len bytes or be
/// NULL when out_len is 0; out_written and out_required must point to size_t
/// values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_merge_report_splices_influencing_json(
    report: *const SidereonSp3MergeReport,
    from_j2000_s: f64,
    through_j2000_s: f64,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => out_len], [report]);
    influencing_json(
        "sidereon_sp3_merge_report_splices_influencing_json",
        report,
        [from_j2000_s, through_j2000_s],
        out,
        out_len,
        out_written,
        out_required,
        |report, window| report.inner.splices_influencing(window),
    )
}

/// Copy every violation of continuity in a merged product, changes of source and faults within one source alike,
/// that the interpolations of an evaluation window rest on, as a JSON array of
/// the splice objects of sidereon_sp3_continuity_verdict_json, or null when the
/// merge did not check continuity. A window that ends before it starts is refused.
///
/// The output uses the variable-length byte contract and is not null-terminated.
///
/// Safety: report must be a live handle; out must point to out_len bytes or be
/// NULL when out_len is 0; out_written and out_required must point to size_t
/// values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_merge_report_violations_influencing_json(
    report: *const SidereonSp3MergeReport,
    from_j2000_s: f64,
    through_j2000_s: f64,
    out: *mut u8,
    out_len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => out_len], [report]);
    influencing_json(
        "sidereon_sp3_merge_report_violations_influencing_json",
        report,
        [from_j2000_s, through_j2000_s],
        out,
        out_len,
        out_written,
        out_required,
        |report, window| {
            report
                .inner
                .continuity
                .as_ref()
                .map(|continuity| continuity.violations_influencing(window))
        },
    )
}

/// Copy the epochs of the product that an artifact stores, ascending, as the SP3
/// file had them. A store of versions 1, 2 and 4, and one of version 3 for a UTC or
/// GLONASS product, has no list of epochs and is refused.
///
/// Safety: artifact must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_interpolant_artifact_product_epochs(
    artifact: *const SidereonPreciseInterpolantArtifact,
    out: *mut SidereonClockEpoch,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_precise_interpolant_artifact_product_epochs";
    clear_outputs!([out_written, out_required; out => len], [artifact]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(artifact, OP, "artifact"));
        let values: Vec<SidereonClockEpoch> = c_try!(handle
            .inner
            .product_epochs()
            .map_err(|error| map_store_epoch_error(OP, error)))
        .iter()
        .map(instant_to_clock_epoch)
        .collect();
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy what an artifact stores of one satellite, one entry per epoch at which the
/// product has a record of it. A satellite that the store does not have is
/// refused, as is a store without a list of epochs.
///
/// Safety: artifact must be a live handle; sat_id must be a null-terminated
/// satellite token; out must point to len entries or be NULL when len is 0;
/// out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_interpolant_artifact_product_records(
    artifact: *const SidereonPreciseInterpolantArtifact,
    sat_id: *const c_char,
    out: *mut SidereonPreciseStoreRecord,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_precise_interpolant_artifact_product_records";
    clear_outputs!(
        [out_written, out_required; out => len],
        [artifact],
        [crate::text_ranges(crate::MAX_SATELLITE_TOKEN_BYTES, [sat_id])]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let artifact = c_try!(require_ref(artifact, OP, "artifact"));
        let satellite = c_try!(parse_satellite_token(OP, sat_id));
        let rows: Vec<_> = c_try!(artifact
            .inner
            .product_records(satellite)
            .map_err(|error| map_store_epoch_error(OP, error)))
        .iter()
        .map(|record| SidereonPreciseStoreRecord {
            epoch_index: record.epoch_index,
            has_position_ecef_m: record.position_ecef_m.is_some(),
            position_ecef_m: record.position_ecef_m.unwrap_or([0.0; 3]),
            has_clock_s: record.clock_s.is_some(),
            clock_s: record.clock_s.unwrap_or(0.0),
            clock_event: record.clock_event,
        })
        .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Write whether an artifact is mapped from its file. One that was opened from bytes
/// in memory is not.
///
/// Safety: artifact must be a live handle and out_mapped must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_interpolant_artifact_is_memory_mapped(
    artifact: *const SidereonPreciseInterpolantArtifact,
    out_mapped: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_precise_interpolant_artifact_is_memory_mapped";
    clear_outputs!([out_mapped], [artifact]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_mapped, OP, "out_mapped"));
        let handle = c_try!(require_ref(artifact, OP, "artifact"));
        *out = handle.inner.is_memory_mapped();
        SidereonStatus::Ok
    })
}

/// Build a sample source whose clocks are interpolated with cubic splines, one per
/// arc between clock events, instead of straight lines. Positions are
/// interpolated as in the other sample sources. accuracy NULL gives a source
/// without accuracies; otherwise its entries belong to the samples at the same
/// places. gap_threshold_factor of 0 or less takes the default of the engine.
///
/// On success the caller owns *out_handle and releases it with
/// sidereon_precise_ephemeris_samples_free. On a refusal of the samples *out_error
/// names the reason and, where there is one, the satellite.
///
/// Safety: samples must point to count entries; accuracy must be NULL or point to
/// count entries; out_handle and out_error must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_ephemeris_samples_from_cubic_clock_samples(
    samples: *const SidereonPreciseEphemerisSampleV2,
    accuracy: *const SidereonPreciseEphemerisAccuracySampleV2,
    count: usize,
    gap_threshold_factor: f64,
    out_handle: *mut *mut SidereonPreciseEphemerisSamples,
    out_error: *mut SidereonPreciseSamplesError,
) -> SidereonStatus {
    const OP: &str = "sidereon_precise_ephemeris_samples_from_cubic_clock_samples";
    clear_outputs!([out_handle, out_error], [samples => count, accuracy => count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_handle, OP, "out_handle"));
        *out = ptr::null_mut();
        let out_error = c_try!(require_out(out_error, OP, "out_error"));
        let rows = c_try!(require_filled_slice(samples, count, OP, "samples"));
        let options = c_try!(interpolation_options_from_c(OP, gap_threshold_factor));
        let mut parsed = Vec::with_capacity(rows.len());
        for row in rows {
            parsed.push(c_try!(crate::precise::precise_sample_from_c_v2(OP, row)));
        }
        let accuracy = if accuracy.is_null() {
            None
        } else {
            Some(c_try!(require_slice(accuracy, count, OP, "accuracy")))
        };
        let source = match accuracy {
            None => PreciseEphemerisSamples::from_cubic_clock_samples(parsed),
            Some(accuracy) => {
                let mut sidecars = Vec::with_capacity(accuracy.len());
                for row in accuracy {
                    sidecars.push(c_try!(crate::precise::accuracy_sample_from_c_v2(OP, row)));
                }
                PreciseEphemerisSamples::from_cubic_clock_samples_with_accuracy(parsed, sidecars)
            }
        };
        let source = match source {
            Ok(source) => source.with_interpolation_options(options),
            Err(error) => {
                *out_error = crate::precise::precise_samples_error_to_c(&error);
                return crate::precise::map_precise_samples_error(OP, error);
            }
        };
        write_boxed_handle(
            out,
            SidereonPreciseEphemerisSamples {
                inner: source,
                source_samples_v2: Some(rows.to_vec()),
                source_accuracy_v2: accuracy.map(<[_]>::to_vec),
            },
        );
        SidereonStatus::Ok
    })
}
