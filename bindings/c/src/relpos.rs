use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};
use sidereon::rtk_filter::{
    rtklib_satellite_number, rtklib_satellite_system, RelposAmbiguityMode, RelposEpoch,
    RelposError, RelposGlonassAmbiguityMode, RelposMode, RelposObservation, RelposOptions,
    RelposReceiver, RelposRoverFix, RelposStatus, RtklibRelpos,
};

/// Largest one-based RTKLIB satellite number.
pub const SIDEREON_RTKLIB_MAXSAT: usize = 221;
const _: () = assert!(SIDEREON_RTKLIB_MAXSAT == sidereon::rtk_filter::RTKLIB_MAXSAT);

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonRelposMode {
    Kinematic = 0,
    Static = 1,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonRelposAmbiguityMode {
    Off = 0,
    Continuous = 1,
    Instantaneous = 2,
    FixAndHold = 3,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonRelposGlonassAmbiguityMode {
    Off = 0,
    On = 1,
    Autocal = 2,
    FixAndHold = 3,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonRelposReceiver {
    Rover = 1,
    Base = 2,
}

#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub enum SidereonRelposStatus {
    None = 0,
    Fixed = 1,
    Float = 2,
    Differential = 4,
    Single = 5,
}

/// Receiver options. Systems is a bit mask with bit i for SidereonGnssSystem i.
/// Receiver arrays put the rover first. Carrier indices start at zero.
/// Initialize with sidereon_relpos_options_default before setting overrides.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonRelposOptions {
    /// SidereonRelposMode code.
    pub mode: u32,
    pub dynamics: bool,
    pub frequencies: usize,
    pub systems: u32,
    pub elevation_mask_rad: f64,
    /// SidereonRelposAmbiguityMode code.
    pub ambiguity_mode: u32,
    /// SidereonRelposGlonassAmbiguityMode code.
    pub glonass_ambiguity_mode: u32,
    pub beidou_ambiguities: bool,
    pub ambiguity_filter: bool,
    pub max_outage: u32,
    pub min_lock: i32,
    pub min_fix_satellites: i32,
    pub min_hold_satellites: i32,
    pub min_drop_satellites: i32,
    pub min_fix: i32,
    pub code_phase_ratio: [f64; 3],
    pub phase_error_m: f64,
    pub phase_error_elevation_m: f64,
    pub phase_error_baseline_m: f64,
    pub satellite_clock_stability: f64,
    pub initial_bias_std_cycles: f64,
    pub bias_process_noise: f64,
    pub ratio_threshold: f64,
    pub max_position_variance_m2: f64,
    pub min_ratio_threshold: f64,
    pub max_ratio_threshold: f64,
    pub ambiguity_elevation_mask_rad: f64,
    pub hold_elevation_mask_rad: f64,
    pub slip_threshold_m: f64,
    pub hold_variance_cycles2: f64,
    pub max_age_s: f64,
    pub max_innovation_m: [f64; 2],
    pub iterations: usize,
    pub base_ecef_m: [f64; 3],
    pub solid_earth_tide: bool,
    pub antenna_offset_enu_m: [[[f64; 3]; 3]; 2],
    pub antenna_delta_enu_m: [[f64; 3]; 2],
}

/// The engine's defaults. A filter can be created from them.
#[no_mangle]
pub extern "C" fn sidereon_relpos_options_default() -> SidereonRelposOptions {
    let options = RelposOptions::default();
    SidereonRelposOptions {
        mode: match options.mode {
            RelposMode::Kinematic => SidereonRelposMode::Kinematic as u32,
            RelposMode::Static => SidereonRelposMode::Static as u32,
            _ => u32::MAX,
        },
        dynamics: options.dynamics,
        frequencies: options.frequencies,
        systems: options
            .systems
            .iter()
            .fold(0, |mask, &s| mask | (1 << gnss_system_to_c(s) as u32)),
        elevation_mask_rad: options.elevation_mask_rad,
        ambiguity_mode: match options.ambiguity_mode {
            RelposAmbiguityMode::Off => SidereonRelposAmbiguityMode::Off as u32,
            RelposAmbiguityMode::Continuous => SidereonRelposAmbiguityMode::Continuous as u32,
            RelposAmbiguityMode::Instantaneous => SidereonRelposAmbiguityMode::Instantaneous as u32,
            RelposAmbiguityMode::FixAndHold => SidereonRelposAmbiguityMode::FixAndHold as u32,
            _ => u32::MAX,
        },
        glonass_ambiguity_mode: match options.glonass_ambiguity_mode {
            RelposGlonassAmbiguityMode::Off => SidereonRelposGlonassAmbiguityMode::Off as u32,
            RelposGlonassAmbiguityMode::On => SidereonRelposGlonassAmbiguityMode::On as u32,
            RelposGlonassAmbiguityMode::Autocal => {
                SidereonRelposGlonassAmbiguityMode::Autocal as u32
            }
            RelposGlonassAmbiguityMode::FixAndHold => {
                SidereonRelposGlonassAmbiguityMode::FixAndHold as u32
            }
            _ => u32::MAX,
        },
        beidou_ambiguities: options.beidou_ambiguities,
        ambiguity_filter: options.ambiguity_filter,
        max_outage: options.max_outage,
        min_lock: options.min_lock,
        min_fix_satellites: options.min_fix_satellites,
        min_hold_satellites: options.min_hold_satellites,
        min_drop_satellites: options.min_drop_satellites,
        min_fix: options.min_fix,
        code_phase_ratio: options.code_phase_ratio,
        phase_error_m: options.phase_error_m,
        phase_error_elevation_m: options.phase_error_elevation_m,
        phase_error_baseline_m: options.phase_error_baseline_m,
        satellite_clock_stability: options.satellite_clock_stability,
        initial_bias_std_cycles: options.initial_bias_std_cycles,
        bias_process_noise: options.bias_process_noise,
        ratio_threshold: options.ratio_threshold,
        max_position_variance_m2: options.max_position_variance_m2,
        min_ratio_threshold: options.min_ratio_threshold,
        max_ratio_threshold: options.max_ratio_threshold,
        ambiguity_elevation_mask_rad: options.ambiguity_elevation_mask_rad,
        hold_elevation_mask_rad: options.hold_elevation_mask_rad,
        slip_threshold_m: options.slip_threshold_m,
        hold_variance_cycles2: options.hold_variance_cycles2,
        max_age_s: options.max_age_s,
        max_innovation_m: options.max_innovation_m,
        iterations: options.iterations,
        base_ecef_m: options.base_ecef_m,
        solid_earth_tide: options.solid_earth_tide,
        antenna_offset_enu_m: options.antenna_offset_enu_m,
        antenna_delta_enu_m: options.antenna_delta_enu_m,
    }
}

impl SidereonRelposOptions {
    fn to_core(self, op: &str) -> Result<RelposOptions, SidereonStatus> {
        Ok(RelposOptions::default()
            .with_mode(match self.mode {
                x if x == SidereonRelposMode::Kinematic as u32 => RelposMode::Kinematic,
                x if x == SidereonRelposMode::Static as u32 => RelposMode::Static,
                _ => return Err(extra_invalid_arg(op, "invalid mode")),
            })
            .with_dynamics(self.dynamics)
            .with_frequencies(self.frequencies)
            .with_systems(
                (0..u32::BITS)
                    .filter(|&bit| self.systems & (1 << bit) != 0)
                    .map(|bit| gnss_system_from_c_code(op, "systems", bit))
                    .collect::<Result<_, _>>()?,
            )
            .with_elevation_mask_rad(self.elevation_mask_rad)
            .with_ambiguity_mode(match self.ambiguity_mode {
                x if x == SidereonRelposAmbiguityMode::Off as u32 => RelposAmbiguityMode::Off,
                x if x == SidereonRelposAmbiguityMode::Continuous as u32 => {
                    RelposAmbiguityMode::Continuous
                }
                x if x == SidereonRelposAmbiguityMode::Instantaneous as u32 => {
                    RelposAmbiguityMode::Instantaneous
                }
                x if x == SidereonRelposAmbiguityMode::FixAndHold as u32 => {
                    RelposAmbiguityMode::FixAndHold
                }
                _ => return Err(extra_invalid_arg(op, "invalid ambiguity_mode")),
            })
            .with_glonass_ambiguity_mode(match self.glonass_ambiguity_mode {
                x if x == SidereonRelposGlonassAmbiguityMode::Off as u32 => {
                    RelposGlonassAmbiguityMode::Off
                }
                x if x == SidereonRelposGlonassAmbiguityMode::On as u32 => {
                    RelposGlonassAmbiguityMode::On
                }
                x if x == SidereonRelposGlonassAmbiguityMode::Autocal as u32 => {
                    RelposGlonassAmbiguityMode::Autocal
                }
                x if x == SidereonRelposGlonassAmbiguityMode::FixAndHold as u32 => {
                    RelposGlonassAmbiguityMode::FixAndHold
                }
                _ => return Err(extra_invalid_arg(op, "invalid glonass_ambiguity_mode")),
            })
            .with_beidou_ambiguities(self.beidou_ambiguities)
            .with_ambiguity_filter(self.ambiguity_filter)
            .with_max_outage(self.max_outage)
            .with_min_lock(self.min_lock)
            .with_min_fix_satellites(self.min_fix_satellites)
            .with_min_hold_satellites(self.min_hold_satellites)
            .with_min_drop_satellites(self.min_drop_satellites)
            .with_min_fix(self.min_fix)
            .with_code_phase_ratio(self.code_phase_ratio)
            .with_phase_error_m(self.phase_error_m)
            .with_phase_error_elevation_m(self.phase_error_elevation_m)
            .with_phase_error_baseline_m(self.phase_error_baseline_m)
            .with_satellite_clock_stability(self.satellite_clock_stability)
            .with_initial_bias_std_cycles(self.initial_bias_std_cycles)
            .with_bias_process_noise(self.bias_process_noise)
            .with_ratio_threshold(self.ratio_threshold)
            .with_max_position_variance_m2(self.max_position_variance_m2)
            .with_min_ratio_threshold(self.min_ratio_threshold)
            .with_max_ratio_threshold(self.max_ratio_threshold)
            .with_ambiguity_elevation_mask_rad(self.ambiguity_elevation_mask_rad)
            .with_hold_elevation_mask_rad(self.hold_elevation_mask_rad)
            .with_slip_threshold_m(self.slip_threshold_m)
            .with_hold_variance_cycles2(self.hold_variance_cycles2)
            .with_max_age_s(self.max_age_s)
            .with_max_innovation_m(self.max_innovation_m)
            .with_iterations(self.iterations)
            .with_base_ecef_m(self.base_ecef_m)
            .with_solid_earth_tide(self.solid_earth_tide)
            .with_antenna_offset_enu_m(self.antenna_offset_enu_m)
            .with_antenna_delta_enu_m(self.antenna_delta_enu_m))
    }
}

/// One receiver observation with the satellite state at transmission.
/// Use GPST, RTKLIB PRNs and up to three carriers. Zero denotes absent
/// measurements. Set satellite_health to -1 for missing ephemerides.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy, Default)]
pub struct SidereonRelposObservation {
    /// SidereonGnssSystem code.
    pub system: u32,
    pub prn: u16,
    /// SidereonRelposReceiver code.
    pub receiver: u32,
    pub time: SidereonRtklibEpoch,
    pub codes: [u8; 3],
    pub lli: [u8; 3],
    pub frequency_hz: [f64; 3],
    pub carrier_phase_cycles: [f64; 3],
    pub pseudorange_m: [f64; 3],
    pub satellite_position_m: [f64; 3],
    pub satellite_clock_s: f64,
    pub ephemeris_variance_m2: f64,
    pub satellite_health: i32,
}

/// Single-point solution for the rover with one angle pair per rover observation.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonRelposRoverFix {
    pub solved: bool,
    pub time: SidereonRtklibEpoch,
    pub ecef_m: [f64; 3],
    /// SidereonRelposStatus code.
    pub status: u8,
    pub satellites: u8,
    pub ratio: f32,
    pub azimuth_elevation_rad: *const SidereonAzimuthElevationRad,
    pub angle_count: usize,
}

/// Rover observations first, then base observations, each in satellite number order.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonRelposEpoch {
    pub observations: *const SidereonRelposObservation,
    pub observation_count: usize,
    pub rover_fix: SidereonRelposRoverFix,
}

impl SidereonRelposEpoch {
    unsafe fn to_core(self, op: &str) -> Result<RelposEpoch, SidereonStatus> {
        let rows = require_slice(
            self.observations,
            self.observation_count,
            op,
            "observations",
        )?;
        let mut observations = Vec::with_capacity(rows.len());
        for row in rows {
            let system = gnss_system_from_c_code(op, "system", row.system)?;
            let receiver = match row.receiver {
                x if x == SidereonRelposReceiver::Rover as u32 => RelposReceiver::Rover,
                x if x == SidereonRelposReceiver::Base as u32 => RelposReceiver::Base,
                _ => return Err(extra_invalid_arg(op, "invalid receiver")),
            };
            let time = rtklib_epoch_from_c(op, "time", row.time)?;
            let mut obs = RelposObservation::new(system, row.prn, receiver, time);
            obs.codes = row.codes;
            obs.lli = row.lli;
            obs.frequency_hz = row.frequency_hz;
            obs.carrier_phase_cycles = row.carrier_phase_cycles;
            obs.pseudorange_m = row.pseudorange_m;
            obs.satellite_position_m = row.satellite_position_m;
            obs.satellite_clock_s = row.satellite_clock_s;
            obs.ephemeris_variance_m2 = row.ephemeris_variance_m2;
            obs.satellite_health = row.satellite_health;
            observations.push(obs);
        }
        let raw = self.rover_fix;
        let time = rtklib_epoch_from_c(op, "rover_fix.time", raw.time)?;
        let mut fix = RelposRoverFix::new(raw.solved, time, raw.ecef_m);
        fix.status = RelposStatus::from_rtklib_code(raw.status)
            .ok_or_else(|| extra_invalid_arg(op, "invalid rover status"))?;
        fix.satellites = raw.satellites;
        fix.ratio = raw.ratio;
        fix.azimuth_elevation_rad =
            crate::dop::azimuth_elevation_pairs(op, raw.azimuth_elevation_rad, raw.angle_count)?;
        Ok(RelposEpoch::new(observations, fix))
    }
}

/// Persistent relative-positioning filter. Release with sidereon_rtklib_relpos_free.
pub struct SidereonRtklibRelpos {
    inner: RtklibRelpos,
}

/// Current filter output. Both positions are ECEF metres. Fixed covariance
/// is column-major. Status uses SidereonRelposStatus values.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy, Default)]
pub struct SidereonRelposSolution {
    pub status: u8,
    pub satellites: u8,
    pub ratio: f32,
    pub fix_count: i32,
    pub relative_epochs: u64,
    pub position_ecef_m: [f64; 3],
    pub base_ecef_m: [f64; 3],
    pub fixed_state: [f64; 3],
    pub fixed_covariance: [f64; 9],
}

fn relpos_error(op: &str, error: RelposError) -> SidereonStatus {
    use serde_json::json;
    let (kind, fields) = match &error {
        RelposError::InvalidOptions(field) => ("invalid_options", json!({"field": field})),
        RelposError::UnknownSatellite { system, prn } => (
            "unknown_satellite",
            json!({"system": system.letter(), "prn": prn}),
        ),
        RelposError::ObservationOrder => ("observation_order", json!({})),
        RelposError::RoverAngles { expected, found } => (
            "rover_angles",
            json!({"expected": expected, "found": found}),
        ),
        RelposError::NonFiniteObservation {
            system,
            prn,
            receiver,
        } => (
            "non_finite_observation",
            json!({"system": system.letter(), "prn": prn, "receiver": format!("{receiver:?}")}),
        ),
        RelposError::NonFiniteRoverFix => ("non_finite_rover_fix", json!({})),
        RelposError::NonFiniteState => ("non_finite_state", json!({})),
        _ => ("unknown", json!({"message": error.to_string()})),
    };
    record_engine_error(
        SidereonEngineErrorFamily::Relpos,
        op,
        json!({"kind":kind, "fields":fields}),
    );
    set_last_error(format!("{op}: {error}"));
    match error {
        RelposError::NonFiniteState => SidereonStatus::Solve,
        _ => SidereonStatus::InvalidArgument,
    }
}

/// Map a SidereonGnssSystem code and PRN to a one-based RTKLIB satellite number.
/// QZSS PRNs start at 193 and SBAS PRNs at 120.
///
/// Safety: out_sat must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_satellite_number(
    system: u32,
    prn: u16,
    out_sat: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_satellite_number";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_sat, OP, "out_sat"));
        out.write(0);
        let system = c_try!(gnss_system_from_c_code(OP, "system", system));
        let Some(sat) = rtklib_satellite_number(system, prn) else {
            return relpos_error(OP, RelposError::UnknownSatellite { system, prn });
        };
        out.write(sat);
        SidereonStatus::Ok
    })
}

/// Recover the SidereonGnssSystem code and PRN for a one-based satellite number.
///
/// Safety: outputs must be writable and disjoint.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_satellite_system(
    sat: usize,
    out_system: *mut u32,
    out_prn: *mut u16,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_satellite_system";
    clear_outputs!([out_system, out_prn], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let system_range = c_try!(checked_output_range(OP, out_system, 1, "out_system"));
        let prn_range = c_try!(checked_output_range(OP, out_prn, 1, "out_prn"));
        c_try!(reject_overlapping_outputs(
            OP,
            system_range,
            prn_range,
            "out_system",
            "out_prn"
        ));
        out_system.write(0);
        out_prn.write(0);
        let Some((system, prn)) = rtklib_satellite_system(sat) else {
            return extra_invalid_arg(OP, "invalid satellite number");
        };
        out_system.write(gnss_system_to_c(system) as u32);
        out_prn.write(prn);
        SidereonStatus::Ok
    })
}

/// Create a filter for a single baseline. Options are copied.
///
/// Safety: options must be readable and out_filter must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_relpos_new(
    options: *const SidereonRelposOptions,
    out_filter: *mut *mut SidereonRtklibRelpos,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_relpos_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_filter, OP, "out_filter"));
        let options = require_ref(options, OP, "options").and_then(|o| o.to_core(OP));
        out.write(ptr::null_mut());
        match RtklibRelpos::new(c_try!(options)) {
            Ok(inner) => {
                write_boxed_handle(out, SidereonRtklibRelpos { inner });
                SidereonStatus::Ok
            }
            Err(err) => relpos_error(OP, err),
        }
    })
}

/// Apply one epoch. An error preserves the filter. On success out_solved
/// reports the rover fix. Read the solution status for the relative result.
///
/// Safety: filter must be live and exclusively held. Supply a readable epoch
/// and its arrays, and a writable out_solved. It may point to epoch->rover_fix.solved.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_relpos_update(
    filter: *mut SidereonRtklibRelpos,
    epoch: *const SidereonRelposEpoch,
    out_solved: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_relpos_update";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            OP,
            out_solved,
            "out_solved",
            filter,
            "filter"
        ));
        let out = c_try!(require_out(out_solved, OP, "out_solved"));
        // The caller may reuse rover_fix.solved for the result.
        let epoch = require_ref(epoch, OP, "epoch").and_then(|epoch| epoch.to_core(OP));
        out.write(false);
        let epoch = c_try!(epoch);
        let filter = c_try!(require_mut(filter, OP, "filter"));
        match filter.inner.update(&epoch) {
            Ok(value) => {
                out.write(value);
                SidereonStatus::Ok
            }
            Err(err) => relpos_error(OP, err),
        }
    })
}

/// Copy the current solution, including the fixed state and covariance.
///
/// Safety: supply a live filter and writable output.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_relpos_solution(
    filter: *const SidereonRtklibRelpos,
    out: *mut SidereonRelposSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_relpos_solution";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", filter, "filter"
        ));
        let out = c_try!(require_out(out, OP, "out"));
        out.write(SidereonRelposSolution::default());
        let f = &c_try!(require_ref(filter, OP, "filter")).inner;
        let mut result = SidereonRelposSolution {
            status: f.status().rtklib_code(),
            satellites: f.satellites(),
            ratio: f.ratio(),
            fix_count: f.fix_count(),
            relative_epochs: f.relative_epochs(),
            position_ecef_m: f.position_ecef_m(),
            base_ecef_m: f.base_ecef_m(),
            ..Default::default()
        };
        result.fixed_state.copy_from_slice(f.fixed_state());
        result
            .fixed_covariance
            .copy_from_slice(f.fixed_covariance());
        out.write(result);
        SidereonStatus::Ok
    })
}

/// Whether satellite sat (one-based) has a valid phase on carrier frequency (zero-based).
///
/// Safety: supply a live filter and writable output.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_relpos_valid_satellite(
    filter: *const SidereonRtklibRelpos,
    sat: usize,
    frequency: usize,
    out: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_relpos_valid_satellite";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            OP, out, "out", filter, "filter"
        ));
        let out = c_try!(require_out(out, OP, "out"));
        out.write(false);
        let filter = c_try!(require_ref(filter, OP, "filter"));
        out.write(filter.inner.valid_satellite(sat, frequency));
        SidereonStatus::Ok
    })
}

/// Copy the float state, XYZ metres then carrier biases in cycles.
/// Pass NULL and zero capacity to query the required number of doubles.
///
/// Safety: supply a live filter and disjoint writable outputs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_relpos_state(
    filter: *const SidereonRtklibRelpos,
    out: *mut f64,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_relpos_state";
    clear_outputs!([out_written, out_required; out => capacity], [filter]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            filter,
            "filter"
        ));
        let filter = c_try!(require_ref(filter, OP, "filter"));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            filter.inner.state(),
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy the float covariance, column-major and square in the float state length.
/// Pass NULL and zero capacity to query the required number of doubles.
///
/// Safety: supply a live filter and disjoint writable outputs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_relpos_covariance(
    filter: *const SidereonRtklibRelpos,
    out: *mut f64,
    capacity: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_relpos_covariance";
    clear_outputs!([out_written, out_required; out => capacity], [filter]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_handle_copy_counts(
            OP,
            out,
            capacity,
            out_written,
            out_required,
            filter,
            "filter"
        ));
        let filter = c_try!(require_ref(filter, OP, "filter"));
        c_try!(copy_prefix_to_c(
            OP,
            "out",
            filter.inner.covariance(),
            out,
            capacity,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Release the filter. NULL is accepted.
///
/// Safety: a live filter must be released exactly once with exclusive access.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_relpos_free(filter: *mut SidereonRtklibRelpos) {
    free_boxed(filter);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn satellite_numbers_cover_every_constellation() {
        for sat in 1..=SIDEREON_RTKLIB_MAXSAT {
            let (system, prn) = rtklib_satellite_system(sat).unwrap();
            let (mut code, mut number, mut back) = (0, 0, 0);
            unsafe {
                assert_eq!(
                    sidereon_rtklib_satellite_system(sat, &mut code, &mut number),
                    SidereonStatus::Ok
                );
                assert_eq!((code, number), (gnss_system_to_c(system) as u32, prn));
                assert_eq!(
                    sidereon_rtklib_satellite_number(code, number, &mut back),
                    SidereonStatus::Ok
                );
            }
            assert_eq!(back, sat);
        }
    }

    #[test]
    fn filter_creation_validates_overlapping_options() {
        union Storage {
            options: SidereonRelposOptions,
            filter: *mut SidereonRtklibRelpos,
        }
        let mut options = sidereon_relpos_options_default();
        options.mode = SidereonRelposMode::Static as u32;
        options.dynamics = true;
        options.glonass_ambiguity_mode = SidereonRelposGlonassAmbiguityMode::Off as u32;
        options.base_ecef_m = [6378137.0, 0.0, 0.0];
        let mut storage = Storage { options };
        unsafe {
            assert_eq!(
                sidereon_rtklib_relpos_new(&raw const storage.options, &raw mut storage.filter),
                SidereonStatus::InvalidArgument
            );
            assert!(storage.filter.is_null());
        }
    }

    #[test]
    fn relative_epochs_preserve_states_and_reject_bad_fixes() {
        let mut options = sidereon_relpos_options_default();
        let mut filter = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_rtklib_relpos_new(&options, &mut filter) },
            SidereonStatus::Ok
        );
        // The default options make a filter.
        unsafe { sidereon_rtklib_relpos_free(filter) };
        filter = ptr::null_mut();
        let base = [6378137.0, 0.0, 0.0];
        options.dynamics = false;
        options.frequencies = 1;
        options.mode = SidereonRelposMode::Static as u32;
        options.glonass_ambiguity_mode = SidereonRelposGlonassAmbiguityMode::Off as u32;
        options.systems = 1 << SidereonGnssSystem::Gps as u32;
        options.base_ecef_m = base;
        options.antenna_delta_enu_m[0] = [0.02, -0.04, 0.1];
        let mut reference = RelposOptions::default();
        reference.dynamics = false;
        reference.frequencies = 1;
        reference.mode = RelposMode::Static;
        reference.glonass_ambiguity_mode = RelposGlonassAmbiguityMode::Off;
        reference.systems = vec![GnssSystem::Gps];
        reference.base_ecef_m = base;
        reference.antenna_delta_enu_m[0] = options.antenna_delta_enu_m[0];
        assert_eq!(options.to_core("options").unwrap(), reference);
        let mut expected = RtklibRelpos::new(reference).unwrap();
        assert_eq!(
            unsafe { sidereon_rtklib_relpos_new(&options, &mut filter) },
            SidereonStatus::Ok
        );
        let satellites = [
            [26560000.0, 0.0, 0.0],
            [18000000.0, 19000000.0, 0.0],
            [18000000.0, 0.0, 19000000.0],
            [18000000.0, -19000000.0, 0.0],
            [18000000.0, 0.0, -19000000.0],
            [21000000.0, 10000000.0, -12000000.0],
        ];
        let angles = [SidereonAzimuthElevationRad {
            azimuth_rad: 0.1,
            elevation_rad: 0.7,
        }; 6];
        for (seconds, reuse_fix) in [(630000000, true), (630000030, false)] {
            let time = sidereon::astro::time::RtklibEpoch::new(seconds, 0.125).unwrap();
            let mut inputs = Vec::new();
            let mut rows = Vec::new();
            for (receiver, code) in [
                (RelposReceiver::Rover, SidereonRelposReceiver::Rover),
                (RelposReceiver::Base, SidereonRelposReceiver::Base),
            ] {
                for (i, &position) in satellites.iter().enumerate() {
                    let mut obs =
                        RelposObservation::new(GnssSystem::Gps, i as u16 + 1, receiver, time);
                    obs.satellite_position_m = position;
                    obs.satellite_health = 0;
                    obs.codes[0] = 1;
                    obs.frequency_hz[0] = 1_575_420_000.0;
                    obs.pseudorange_m[0] = 22_000_000.0;
                    obs.carrier_phase_cycles[0] = 115_610_000.0;
                    rows.push(SidereonRelposObservation {
                        system: SidereonGnssSystem::Gps as u32,
                        receiver: code as u32,
                        time: rtklib_epoch_to_c(time),
                        prn: obs.prn,
                        satellite_position_m: position,
                        codes: obs.codes,
                        frequency_hz: obs.frequency_hz,
                        pseudorange_m: obs.pseudorange_m,
                        carrier_phase_cycles: obs.carrier_phase_cycles,
                        ..Default::default()
                    });
                    inputs.push(obs);
                }
            }
            let mut fix = RelposRoverFix::new(true, time, base);
            fix.azimuth_elevation_rad = vec![[0.1, 0.7]; 6];
            let mut epoch = SidereonRelposEpoch {
                observations: rows.as_ptr(),
                observation_count: rows.len(),
                rover_fix: SidereonRelposRoverFix {
                    solved: true,
                    time: rtklib_epoch_to_c(time),
                    ecef_m: base,
                    status: SidereonRelposStatus::Single as u8,
                    satellites: 0,
                    ratio: 0.0,
                    azimuth_elevation_rad: angles.as_ptr(),
                    angle_count: angles.len(),
                },
            };
            let reference = RelposEpoch::new(inputs, fix);
            assert_eq!(unsafe { epoch.to_core("epoch") }.unwrap(), reference);
            let accepted = expected.update(&reference).unwrap();
            let mut solved = false;
            unsafe {
                let output = if reuse_fix {
                    &raw mut epoch.rover_fix.solved
                } else {
                    &raw mut solved
                };
                assert_eq!(
                    sidereon_rtklib_relpos_update(filter, &raw const epoch, output),
                    SidereonStatus::Ok
                );
                assert_eq!(*output, accepted);
                solved = true;
                epoch.rover_fix.ecef_m[2] = f64::NAN;
                assert_eq!(
                    sidereon_rtklib_relpos_update(filter, &epoch, &mut solved),
                    SidereonStatus::InvalidArgument
                );
                assert!(!solved);
                let mut result = SidereonRelposSolution::default();
                assert_eq!(
                    sidereon_rtklib_relpos_solution(filter, &mut result),
                    SidereonStatus::Ok
                );
                assert_eq!(result.relative_epochs, expected.relative_epochs());
                assert!(result.relative_epochs > 0);
                assert_eq!(result.ratio.to_bits(), expected.ratio().to_bits());
                assert_eq!(result.status, expected.status().rtklib_code());
                assert_eq!(result.fix_count, expected.fix_count());
                assert_eq!(result.satellites, expected.satellites());
                assert_eq!(
                    result.position_ecef_m.map(f64::to_bits),
                    expected.position_ecef_m().map(f64::to_bits)
                );
                assert_eq!(
                    result.base_ecef_m.map(f64::to_bits),
                    expected.base_ecef_m().map(f64::to_bits)
                );
                let bits = |values: &[f64]| values.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
                assert_eq!(bits(&result.fixed_state), bits(expected.fixed_state()));
                assert_eq!(
                    bits(&result.fixed_covariance),
                    bits(expected.fixed_covariance())
                );
                for sat in 1..=satellites.len() {
                    let mut valid = false;
                    assert_eq!(
                        sidereon_rtklib_relpos_valid_satellite(filter, sat, 0, &mut valid),
                        SidereonStatus::Ok
                    );
                    assert_eq!(valid, expected.valid_satellite(sat, 0));
                }
                for (get, values) in [
                    (
                        sidereon_rtklib_relpos_state as unsafe extern "C" fn(_, _, _, _, _) -> _,
                        expected.state(),
                    ),
                    (sidereon_rtklib_relpos_covariance, expected.covariance()),
                ] {
                    let (mut written, mut required) = (0, 0);
                    assert_eq!(
                        get(filter, ptr::null_mut(), 0, &mut written, &mut required),
                        SidereonStatus::Ok
                    );
                    assert_eq!(required, values.len());
                    let mut actual = vec![0.0; required];
                    assert_eq!(
                        get(
                            filter,
                            actual.as_mut_ptr(),
                            required,
                            &mut written,
                            &mut required
                        ),
                        SidereonStatus::Ok
                    );
                    assert_eq!(written, values.len());
                    assert_eq!(bits(&actual), bits(values));
                }
            }
        }
        unsafe { sidereon_rtklib_relpos_free(filter) };
    }
}

/// Relative positioning options with an explicit hydrostatic delay switch.
#[repr(C)]
#[non_exhaustive]
#[derive(Clone, Copy)]
pub struct SidereonRelposOptionsV2 {
    pub base: SidereonRelposOptions,
    /// 1 applies the hydrostatic troposphere term. 0 disables it.
    pub hydrostatic_troposphere: u8,
}

#[no_mangle]
pub extern "C" fn sidereon_relpos_options_v2_default() -> SidereonRelposOptionsV2 {
    SidereonRelposOptionsV2 {
        base: sidereon_relpos_options_default(),
        hydrostatic_troposphere: u8::from(RelposOptions::default().hydrostatic_troposphere),
    }
}

/// Create a filter supporting the hydrostatic troposphere switch.
#[no_mangle]
pub unsafe extern "C" fn sidereon_rtklib_relpos_new_v2(
    options: *const SidereonRelposOptionsV2,
    out_filter: *mut *mut SidereonRtklibRelpos,
) -> SidereonStatus {
    const OP: &str = "sidereon_rtklib_relpos_new_v2";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_filter, OP, "out_filter"));
        let options = require_ref(options, OP, "options").copied();
        out.write(ptr::null_mut());
        let options = c_try!(options);
        if options.hydrostatic_troposphere > 1 {
            return extra_invalid_arg(OP, "invalid hydrostatic troposphere flag");
        }
        let mut core = c_try!(options.base.to_core(OP));
        core.hydrostatic_troposphere = options.hydrostatic_troposphere == 1;
        let inner = c_try!(RtklibRelpos::new(core).map_err(|e| relpos_error(OP, e)));
        write_boxed_handle(out, SidereonRtklibRelpos { inner });
        SidereonStatus::Ok
    })
}

#[test]
fn relpos_new_v2_hydrostatic_troposphere_switch_matches_engine() {
    let base = [4_075_580.0, 931_853.0, 4_801_568.0];
    let satellites = [
        [26_560_000.0, 0.0, 0.0],
        [18_000_000.0, 19_000_000.0, 0.0],
        [18_000_000.0, 0.0, 19_000_000.0],
        [18_000_000.0, -19_000_000.0, 0.0],
        [18_000_000.0, 0.0, -19_000_000.0],
        [21_000_000.0, 10_000_000.0, -12_000_000.0],
    ];
    let angles = [SidereonAzimuthElevationRad {
        azimuth_rad: 0.1,
        elevation_rad: 0.7,
    }; 6];
    let time = sidereon::astro::time::RtklibEpoch::new(630_000_000, 0.125).unwrap();
    let mut core_obs = Vec::new();
    let mut c_obs = Vec::new();
    for (receiver, code) in [
        (RelposReceiver::Rover, SidereonRelposReceiver::Rover),
        (RelposReceiver::Base, SidereonRelposReceiver::Base),
    ] {
        for (i, &position) in satellites.iter().enumerate() {
            let mut obs = RelposObservation::new(GnssSystem::Gps, i as u16 + 1, receiver, time);
            obs.satellite_position_m = position;
            obs.satellite_health = 0;
            obs.codes[0] = 1;
            obs.frequency_hz[0] = 1_575_420_000.0;
            obs.pseudorange_m[0] = 22_000_000.0
                + if receiver == RelposReceiver::Rover {
                    50.0
                } else {
                    0.0
                };
            obs.carrier_phase_cycles[0] = 115_610_000.0;
            c_obs.push(SidereonRelposObservation {
                system: SidereonGnssSystem::Gps as u32,
                receiver: code as u32,
                time: rtklib_epoch_to_c(time),
                prn: obs.prn,
                satellite_position_m: position,
                codes: obs.codes,
                frequency_hz: obs.frequency_hz,
                pseudorange_m: obs.pseudorange_m,
                carrier_phase_cycles: obs.carrier_phase_cycles,
                ..Default::default()
            });
            core_obs.push(obs);
        }
    }
    let rover_pos = [base[0] + 1500.0, base[1] + 500.0, base[2] + 800.0];
    let mut core_fix = RelposRoverFix::new(true, time, rover_pos);
    core_fix.azimuth_elevation_rad = vec![[0.1, 0.7]; 6];
    let core_epoch = RelposEpoch::new(core_obs, core_fix);
    let c_epoch = SidereonRelposEpoch {
        observations: c_obs.as_ptr(),
        observation_count: c_obs.len(),
        rover_fix: SidereonRelposRoverFix {
            solved: true,
            time: rtklib_epoch_to_c(time),
            ecef_m: rover_pos,
            status: SidereonRelposStatus::Single as u8,
            satellites: 0,
            ratio: 0.0,
            azimuth_elevation_rad: angles.as_ptr(),
            angle_count: angles.len(),
        },
    };

    for hydro in [0u8, 1u8] {
        let mut opts_v2 = sidereon_relpos_options_v2_default();
        opts_v2.base.dynamics = false;
        opts_v2.base.frequencies = 1;
        opts_v2.base.mode = SidereonRelposMode::Static as u32;
        opts_v2.base.glonass_ambiguity_mode = SidereonRelposGlonassAmbiguityMode::Off as u32;
        opts_v2.base.systems = 1 << SidereonGnssSystem::Gps as u32;
        opts_v2.base.base_ecef_m = base;
        opts_v2.hydrostatic_troposphere = hydro;

        let mut core_opts = RelposOptions::default();
        core_opts.dynamics = false;
        core_opts.frequencies = 1;
        core_opts.mode = RelposMode::Static;
        core_opts.glonass_ambiguity_mode = RelposGlonassAmbiguityMode::Off;
        core_opts.systems = vec![GnssSystem::Gps];
        core_opts.base_ecef_m = base;
        core_opts.hydrostatic_troposphere = hydro == 1;
        let mut expected = RtklibRelpos::new(core_opts).unwrap();
        let exp_ok = expected.update(&core_epoch).unwrap();

        let mut filter = ptr::null_mut();
        let mut solved = false;
        unsafe {
            assert_eq!(
                sidereon_rtklib_relpos_new_v2(&opts_v2, &mut filter),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_rtklib_relpos_update(filter, &c_epoch, &mut solved),
                SidereonStatus::Ok
            );
            assert_eq!(solved, exp_ok);
            let mut sol = SidereonRelposSolution::default();
            assert_eq!(
                sidereon_rtklib_relpos_solution(filter, &mut sol),
                SidereonStatus::Ok
            );
            assert_eq!(
                sol.position_ecef_m.map(f64::to_bits),
                expected.position_ecef_m().map(f64::to_bits)
            );
            assert_eq!(sol.ratio.to_bits(), expected.ratio().to_bits());
            sidereon_rtklib_relpos_free(filter);
        }
    }

    // Invalid flag refused.
    let mut bad = sidereon_relpos_options_v2_default();
    bad.hydrostatic_troposphere = 2;
    let mut filter = ptr::null_mut();
    assert_eq!(
        unsafe { sidereon_rtklib_relpos_new_v2(&bad, &mut filter) },
        SidereonStatus::InvalidArgument
    );
    assert!(filter.is_null());
}
