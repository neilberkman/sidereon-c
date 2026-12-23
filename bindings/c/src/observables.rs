use super::*;

// ===========================================================================

/// Predictor options. Initialize with sidereon_observables_options_init for the
/// engine defaults (L1 carrier, light-time and Sagnac corrections on).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonObservablesOptions {
    /// Carrier frequency in hertz used for the Doppler conversion.
    pub carrier_hz: f64,
    /// Apply fixed-point light-time correction in the geometry substrate.
    pub light_time: bool,
    /// Apply Earth-rotation Sagnac correction in the geometry substrate.
    pub sagnac: bool,
}

/// One satellite's predicted observables at one epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPredictedObservables {
    /// Geometric range, meters.
    pub geometric_range_m: f64,
    /// Range rate (positive receding), meters per second.
    pub range_rate_m_s: f64,
    /// Doppler shift at options.carrier_hz, hertz.
    pub doppler_hz: f64,
    /// Whether sat_clock_s is present.
    pub has_sat_clock_s: bool,
    /// Satellite clock offset, seconds, when present.
    pub sat_clock_s: f64,
    /// Topocentric elevation, degrees.
    pub elevation_deg: f64,
    /// Topocentric azimuth, degrees in [0, 360).
    pub azimuth_deg: f64,
    /// Transmit-time offset from the receive epoch, microseconds.
    pub transmit_offset_us: i64,
    /// Transmit time, seconds since J2000.
    pub transmit_time_j2000_s: f64,
    /// ECEF line-of-sight unit vector (receiver toward satellite).
    pub los_unit: [f64; 3],
    /// Satellite ECEF position, meters.
    pub sat_pos_ecef_m: [f64; 3],
    /// Satellite ECEF velocity, meters per second.
    pub sat_velocity_m_s: [f64; 3],
}

/// Per-satellite status for an emission-epoch state and media batch row.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonEmissionMediaStatus {
    /// The row contains state, clock, ionosphere, and troposphere outputs.
    Valid = 0,
    /// The ephemeris product has no usable state for this satellite and epoch.
    Gap = 1,
    /// The row had a state, but its elevation was below the requested cutoff.
    BelowElevationCutoff = 2,
    /// The scalar evaluator returned a non-gap error.
    Error = 3,
}

/// Options for one-call emission-epoch state and media correction batches.
/// Initialize with sidereon_emission_media_options_init for engine defaults.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEmissionMediaOptions {
    /// Carrier frequency used for ionospheric group delay, hertz.
    pub carrier_hz: f64,
    /// Whether min_elevation_rad is applied.
    pub min_elevation_enabled: bool,
    /// Optional minimum topocentric elevation, radians.
    pub min_elevation_rad: f64,
    /// Whether troposphere correction is enabled.
    pub troposphere_enabled: bool,
    /// Surface meteorology for troposphere correction.
    pub met: SidereonMet,
    /// Optional IONEX handle for ionosphere correction. NULL disables IONEX.
    pub ionex: *const SidereonIonex,
    /// Whether ionex_policy applies to the IONEX correction. False evaluates
    /// the IONEX product under the engine default policy, the one
    /// sidereon_ionex_slant_policy_default returns, so a zero-filled options
    /// struct keeps that default.
    pub ionex_policy_enabled: bool,
    /// Coverage, missing-node and mapping policy for the IONEX correction,
    /// when ionex_policy_enabled is true. An unrecognized tag fails the call
    /// with SIDEREON_STATUS_INVALID_ARGUMENT.
    pub ionex_policy: SidereonIonexSlantPolicy,
}

/// ABI version for `SidereonEmissionMediaOptionsV2`.
pub const SIDEREON_EMISSION_MEDIA_OPTIONS_V2_ABI: u32 = 1;

/// Complete versioned options for emission-epoch state and media batches,
/// mirroring every field of `sidereon_core::observables::EmissionMediaBatchOptions`
/// and `ObservableMediaOptions` (including `MappingModel::Vmf1`, broadcast
/// Klobuchar, broadcast Galileo NeQuick-G, `Ionex`, and `IonexWithPolicy`).
/// Initialize with `sidereon_emission_media_options_v2_init`.
///
/// Fields belonging to an inactive troposphere or ionosphere mode are not read
/// or validated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEmissionMediaOptionsV2 {
    /// ABI version; must be `SIDEREON_EMISSION_MEDIA_OPTIONS_V2_ABI` (1).
    pub abi_version: u32,
    /// Carrier frequency used for ionospheric group delay, hertz.
    pub carrier_hz: f64,
    /// Whether `min_elevation_rad` is applied.
    pub min_elevation_enabled: bool,
    /// Optional minimum topocentric elevation, radians.
    pub min_elevation_rad: f64,
    /// Enable Saastamoinen slant troposphere correction.
    pub troposphere_enabled: bool,
    /// Surface meteorology; read only when `troposphere_enabled` is true.
    pub met: SidereonMet,
    /// `SidereonTropoMappingModel` code; read only when `troposphere_enabled` is true.
    pub tropo_mapping_model: u32,
    /// Site-wise VMF1 hydrostatic `a` coefficient; read only when
    /// `troposphere_enabled` is true and `tropo_mapping_model == Vmf1`.
    pub tropo_vmf1_ah: f64,
    /// Site-wise VMF1 wet `a` coefficient; read only when
    /// `troposphere_enabled` is true and `tropo_mapping_model == Vmf1`.
    pub tropo_vmf1_aw: f64,
    /// `SidereonObservableIonosphereKind` code.
    pub ionosphere_kind: u32,
    /// GPS Klobuchar alpha coefficients `a0..a3`; read only when
    /// `ionosphere_kind == BroadcastKlobuchar`.
    pub klobuchar_alpha: [f64; 4],
    /// GPS Klobuchar beta coefficients `b0..b3`; read only when
    /// `ionosphere_kind == BroadcastKlobuchar`.
    pub klobuchar_beta: [f64; 4],
    /// Galileo NeQuick-G `ai0` coefficient; read only when
    /// `ionosphere_kind == BroadcastGalileoNequickG`.
    pub galileo_nequick_ai0: f64,
    /// Galileo NeQuick-G `ai1` coefficient; read only when
    /// `ionosphere_kind == BroadcastGalileoNequickG`.
    pub galileo_nequick_ai1: f64,
    /// Galileo NeQuick-G `ai2` coefficient; read only when
    /// `ionosphere_kind == BroadcastGalileoNequickG`.
    pub galileo_nequick_ai2: f64,
    /// Live `SidereonIonex` handle; read only when `ionosphere_kind` is
    /// `Ionex` or `IonexWithPolicy`.
    pub ionex: *const SidereonIonex,
    /// Coverage, missing-node, and mapping policy; read only when
    /// `ionosphere_kind == IonexWithPolicy`.
    pub ionex_policy: SidereonIonexSlantPolicy,
}

/// Populate *out_options with the engine's default predictor options (L1
/// carrier, light-time and Sagnac corrections on).
///
/// Safety: out_options must point to a SidereonObservablesOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observables_options_init(
    out_options: *mut SidereonObservablesOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_observables_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_observables_options_init",
                "out_options"
            ));
            let defaults = PredictOptions::default();
            *out_options = SidereonObservablesOptions {
                carrier_hz: defaults.carrier_hz,
                light_time: defaults.light_time,
                sagnac: defaults.sagnac,
            };
            SidereonStatus::Ok
        },
    )
}

/// Copy the observable-state missing-position sentinel into out. The sentinel is
/// three NaN components and is also written for every failed batch element.
///
/// Safety: out_position_ecef_m must point to at least len doubles; len must be
/// at least 3.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observable_state_missing_position_ecef_m(
    out_position_ecef_m: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_position_ecef_m => len.min(3)], []);
    ffi_boundary(
        "sidereon_observable_state_missing_position_ecef_m",
        SidereonStatus::Panic,
        || {
            c_try!(copy_exact_f64s(
                "sidereon_observable_state_missing_position_ecef_m",
                "out_position_ecef_m",
                out_position_ecef_m,
                len,
                &OBSERVABLE_STATE_MISSING_POSITION_ECEF_M,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Populate *out_options with emission media batch defaults.
///
/// Safety: out_options must point to a SidereonEmissionMediaOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_emission_media_options_init(
    out_options: *mut SidereonEmissionMediaOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_emission_media_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_emission_media_options_init",
                "out_options"
            ));
            let met = SurfaceMet::default();
            *out_options = SidereonEmissionMediaOptions {
                carrier_hz: PredictOptions::default().carrier_hz,
                min_elevation_enabled: false,
                min_elevation_rad: 0.0,
                troposphere_enabled: false,
                met: SidereonMet {
                    pressure_hpa: met.pressure_hpa,
                    temperature_k: met.temperature_k,
                    relative_humidity: met.relative_humidity,
                },
                ionex: ptr::null(),
                ionex_policy_enabled: false,
                ionex_policy: sidereon_ionex_slant_policy_default(),
            };
            SidereonStatus::Ok
        },
    )
}

/// Populate `*out_options` with engine defaults for V2 emission-epoch state
/// and media batches (L1 carrier, elevation cutoff disabled, troposphere
/// disabled with standard meteorology and Niell mapping, ionosphere disabled).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_emission_media_options_v2_init(
    out_options: *mut SidereonEmissionMediaOptionsV2,
) -> SidereonStatus {
    const OP: &str = "sidereon_emission_media_options_v2_init";
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        let met = SurfaceMet::default();
        *out_options = SidereonEmissionMediaOptionsV2 {
            abi_version: SIDEREON_EMISSION_MEDIA_OPTIONS_V2_ABI,
            carrier_hz: PredictOptions::default().carrier_hz,
            min_elevation_enabled: false,
            min_elevation_rad: 0.0,
            troposphere_enabled: false,
            met: SidereonMet {
                pressure_hpa: met.pressure_hpa,
                temperature_k: met.temperature_k,
                relative_humidity: met.relative_humidity,
            },
            tropo_mapping_model: SidereonTropoMappingModel::Niell as u32,
            tropo_vmf1_ah: 0.0,
            tropo_vmf1_aw: 0.0,
            ionosphere_kind: SidereonObservableIonosphereKind::None as u32,
            klobuchar_alpha: [0.0; 4],
            klobuchar_beta: [0.0; 4],
            galileo_nequick_ai0: 0.0,
            galileo_nequick_ai1: 0.0,
            galileo_nequick_ai2: 0.0,
            ionex: ptr::null(),
            ionex_policy: sidereon_ionex_slant_policy_default(),
        };
        SidereonStatus::Ok
    })
}

/// Evaluate emission-epoch states, clocks, and media delays from a loaded SP3
/// product in one call using `SidereonEmissionMediaOptionsV2` (exposing VMF1
/// troposphere mapping, broadcast Klobuchar, broadcast Galileo NeQuick-G,
/// IONEX, and IONEX with policy). Output arrays are index-aligned with
/// `satellites`.
///
/// Safety: `sp3` must be a live handle; `satellites` and
/// `emission_epochs_j2000_s` point to `count` entries; `receiver_ecef_m` points
/// to three doubles; `options` may be NULL for engine defaults; output arrays
/// point to `count` (`count * 3` for positions) writable entries.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_sp3_emission_media_batch_at_j2000_s_v2(
    sp3: *const SidereonSp3,
    satellites: *const *const c_char,
    emission_epochs_j2000_s: *const f64,
    count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonEmissionMediaOptionsV2,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_emission_media_batch_at_j2000_s_v2";
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if sp3.is_null() {
            let _ = initialize_emission_media_outputs(
                OP,
                count,
                out_positions_ecef_m,
                out_has_positions,
                out_clocks_s,
                out_has_clocks_s,
                out_ionosphere_slant_delays_m,
                out_has_ionosphere_slant_delays_m,
                out_troposphere_delays_m,
                out_has_troposphere_delays_m,
                out_statuses,
                out_result_statuses,
            );
        }
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        emission_media_batch_v2_common(
            OP,
            &sp3.inner,
            satellites,
            emission_epochs_j2000_s,
            count,
            receiver_ecef_m,
            options,
            out_positions_ecef_m,
            out_has_positions,
            out_clocks_s,
            out_has_clocks_s,
            out_ionosphere_slant_delays_m,
            out_has_ionosphere_slant_delays_m,
            out_troposphere_delays_m,
            out_has_troposphere_delays_m,
            out_statuses,
            out_result_statuses,
        )
    })
}

/// Evaluate emission-epoch states, clocks, and media delays from broadcast
/// ephemeris in one call using `SidereonEmissionMediaOptionsV2` (exposing VMF1
/// troposphere mapping, broadcast Klobuchar, broadcast Galileo NeQuick-G,
/// IONEX, and IONEX with policy). Output arrays are index-aligned with
/// `satellites`.
///
/// Safety: `broadcast` must be a live handle; `satellites` and
/// `emission_epochs_j2000_s` point to `count` entries; `receiver_ecef_m` points
/// to three doubles; `options` may be NULL for engine defaults; output arrays
/// point to `count` (`count * 3` for positions) writable entries.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_broadcast_emission_media_batch_at_j2000_s_v2(
    broadcast: *const SidereonBroadcastEphemeris,
    satellites: *const *const c_char,
    emission_epochs_j2000_s: *const f64,
    count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonEmissionMediaOptionsV2,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_emission_media_batch_at_j2000_s_v2";
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if broadcast.is_null() {
            let _ = initialize_emission_media_outputs(
                OP,
                count,
                out_positions_ecef_m,
                out_has_positions,
                out_clocks_s,
                out_has_clocks_s,
                out_ionosphere_slant_delays_m,
                out_has_ionosphere_slant_delays_m,
                out_troposphere_delays_m,
                out_has_troposphere_delays_m,
                out_statuses,
                out_result_statuses,
            );
        }
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        emission_media_batch_v2_common(
            OP,
            broadcast.inner.as_ref(),
            satellites,
            emission_epochs_j2000_s,
            count,
            receiver_ecef_m,
            options,
            out_positions_ecef_m,
            out_has_positions,
            out_clocks_s,
            out_has_clocks_s,
            out_ionosphere_slant_delays_m,
            out_has_ionosphere_slant_delays_m,
            out_troposphere_delays_m,
            out_has_troposphere_delays_m,
            out_statuses,
            out_result_statuses,
        )
    })
}

/// Evaluate emission-epoch states, clocks, and media delays from a loaded SP3
/// product in one call. Output arrays are index-aligned with satellites.
///
/// Safety: sp3 must be a live handle; satellites and emission_epochs_j2000_s
/// point to count entries; receiver_ecef_m points to three doubles; options may
/// be NULL for defaults. Position output points to count*3 doubles; all other
/// output arrays point to count entries.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_emission_media_batch_at_j2000_s(
    sp3: *const SidereonSp3,
    satellites: *const *const c_char,
    emission_epochs_j2000_s: *const f64,
    count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonEmissionMediaOptions,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    crate::engine_error::observables_error_operation_boundary(
        "sidereon_sp3_emission_media_batch_at_j2000_s",
        SidereonStatus::Panic,
        || {
            if sp3.is_null() {
                let _ = initialize_emission_media_outputs(
                    "sidereon_sp3_emission_media_batch_at_j2000_s",
                    count,
                    out_positions_ecef_m,
                    out_has_positions,
                    out_clocks_s,
                    out_has_clocks_s,
                    out_ionosphere_slant_delays_m,
                    out_has_ionosphere_slant_delays_m,
                    out_troposphere_delays_m,
                    out_has_troposphere_delays_m,
                    out_statuses,
                    out_result_statuses,
                );
            }
            let sp3 = c_try!(require_ref(
                sp3,
                "sidereon_sp3_emission_media_batch_at_j2000_s",
                "sp3"
            ));
            emission_media_batch_common(
                "sidereon_sp3_emission_media_batch_at_j2000_s",
                &sp3.inner,
                satellites,
                emission_epochs_j2000_s,
                count,
                receiver_ecef_m,
                options,
                out_positions_ecef_m,
                out_has_positions,
                out_clocks_s,
                out_has_clocks_s,
                out_ionosphere_slant_delays_m,
                out_has_ionosphere_slant_delays_m,
                out_troposphere_delays_m,
                out_has_troposphere_delays_m,
                out_statuses,
                out_result_statuses,
            )
        },
    )
}

/// Evaluate emission-epoch states, clocks, and media delays from broadcast
/// ephemeris in one call. Output arrays are index-aligned with satellites.
///
/// Safety: broadcast must be a live handle; satellites and
/// emission_epochs_j2000_s point to count entries; receiver_ecef_m points to
/// three doubles; options may be NULL for defaults. Position output points to
/// count*3 doubles; all other output arrays point to count entries.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_emission_media_batch_at_j2000_s(
    broadcast: *const SidereonBroadcastEphemeris,
    satellites: *const *const c_char,
    emission_epochs_j2000_s: *const f64,
    count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonEmissionMediaOptions,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    crate::engine_error::observables_error_operation_boundary(
        "sidereon_broadcast_emission_media_batch_at_j2000_s",
        SidereonStatus::Panic,
        || {
            if broadcast.is_null() {
                let _ = initialize_emission_media_outputs(
                    "sidereon_broadcast_emission_media_batch_at_j2000_s",
                    count,
                    out_positions_ecef_m,
                    out_has_positions,
                    out_clocks_s,
                    out_has_clocks_s,
                    out_ionosphere_slant_delays_m,
                    out_has_ionosphere_slant_delays_m,
                    out_troposphere_delays_m,
                    out_has_troposphere_delays_m,
                    out_statuses,
                    out_result_statuses,
                );
            }
            let broadcast = c_try!(require_ref(
                broadcast,
                "sidereon_broadcast_emission_media_batch_at_j2000_s",
                "broadcast"
            ));
            emission_media_batch_common(
                "sidereon_broadcast_emission_media_batch_at_j2000_s",
                broadcast.inner.as_ref(),
                satellites,
                emission_epochs_j2000_s,
                count,
                receiver_ecef_m,
                options,
                out_positions_ecef_m,
                out_has_positions,
                out_clocks_s,
                out_has_clocks_s,
                out_ionosphere_slant_delays_m,
                out_has_ionosphere_slant_delays_m,
                out_troposphere_delays_m,
                out_has_troposphere_delays_m,
                out_statuses,
                out_result_statuses,
            )
        },
    )
}

#[allow(clippy::too_many_arguments)]
unsafe fn emission_media_batch_common(
    fn_name: &str,
    source: &dyn ObservableEphemerisSource,
    satellites: *const *const c_char,
    emission_epochs_j2000_s: *const f64,
    count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonEmissionMediaOptions,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    // Snapshot and validate every caller-owned input before initializing
    // outputs. Defer any input error until after output initialization to keep
    // the established reset-on-error behavior while supporting in-place use.
    let inputs_result = (|| {
        let sats = satellites_from_c_tokens(fn_name, satellites, count)?;
        let epochs = require_slice(
            emission_epochs_j2000_s,
            count,
            fn_name,
            "emission_epochs_j2000_s",
        )?
        .to_vec();
        let receiver = read_vec3(fn_name, "receiver_ecef_m", receiver_ecef_m)?;
        let options = emission_media_options_from_c(fn_name, options)?;
        Ok((sats, epochs, receiver, options))
    })();
    c_try!(initialize_emission_media_outputs(
        fn_name,
        count,
        out_positions_ecef_m,
        out_has_positions,
        out_clocks_s,
        out_has_clocks_s,
        out_ionosphere_slant_delays_m,
        out_has_ionosphere_slant_delays_m,
        out_troposphere_delays_m,
        out_has_troposphere_delays_m,
        out_statuses,
        out_result_statuses,
    ));
    let (sats, epochs, receiver, options) = c_try!(inputs_result);
    let batch = match observables_emission_media_batch_at_j2000_s(
        source, &sats, &epochs, receiver, options,
    ) {
        Ok(batch) => batch,
        Err(err) => return map_observables_error(fn_name, err),
    };
    write_emission_media_batch(
        fn_name,
        &batch,
        count,
        out_positions_ecef_m,
        out_has_positions,
        out_clocks_s,
        out_has_clocks_s,
        out_ionosphere_slant_delays_m,
        out_has_ionosphere_slant_delays_m,
        out_troposphere_delays_m,
        out_has_troposphere_delays_m,
        out_statuses,
        out_result_statuses,
    )
}

unsafe fn emission_media_options_from_c<'a>(
    fn_name: &str,
    options: *const SidereonEmissionMediaOptions,
) -> Result<EmissionMediaBatchOptions<'a>, SidereonStatus> {
    let options = match options.as_ref() {
        Some(options) => *options,
        None => {
            return Ok(EmissionMediaBatchOptions::default());
        }
    };
    let troposphere = if options.troposphere_enabled {
        Some(ObservableTroposphereCorrection {
            met: emission_met_from_c(fn_name, &options.met)?,
            mapping: MappingModel::Niell,
        })
    } else {
        None
    };
    let ionosphere = if options.ionex.is_null() {
        None
    } else {
        let ionex = require_ref(options.ionex, fn_name, "options.ionex")?;
        if options.ionex_policy_enabled {
            let policy = super::ionex::ionex_slant_policy_from_c(fn_name, options.ionex_policy)?;
            Some(ObservableIonosphereCorrection::IonexWithPolicy(
                &ionex.inner,
                policy,
            ))
        } else {
            Some(ObservableIonosphereCorrection::Ionex(&ionex.inner))
        }
    };
    let media = ObservableMediaOptions::default()
        .with_troposphere(troposphere)
        .with_ionosphere(ionosphere);

    Ok(EmissionMediaBatchOptions::default()
        .with_carrier_hz(options.carrier_hz)
        .with_media(media)
        .with_min_elevation_rad(
            options
                .min_elevation_enabled
                .then_some(options.min_elevation_rad),
        ))
}

#[allow(clippy::too_many_arguments)]
unsafe fn emission_media_batch_v2_common(
    fn_name: &str,
    source: &dyn ObservableEphemerisSource,
    satellites: *const *const c_char,
    emission_epochs_j2000_s: *const f64,
    count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonEmissionMediaOptionsV2,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    let inputs_result = (|| {
        let sats = satellites_from_c_tokens(fn_name, satellites, count)?;
        let epochs = require_slice(
            emission_epochs_j2000_s,
            count,
            fn_name,
            "emission_epochs_j2000_s",
        )?
        .to_vec();
        let receiver = read_vec3(fn_name, "receiver_ecef_m", receiver_ecef_m)?;
        let options = emission_media_options_v2_from_c(fn_name, options)?;
        Ok((sats, epochs, receiver, options))
    })();
    c_try!(initialize_emission_media_outputs(
        fn_name,
        count,
        out_positions_ecef_m,
        out_has_positions,
        out_clocks_s,
        out_has_clocks_s,
        out_ionosphere_slant_delays_m,
        out_has_ionosphere_slant_delays_m,
        out_troposphere_delays_m,
        out_has_troposphere_delays_m,
        out_statuses,
        out_result_statuses,
    ));
    let (sats, epochs, receiver, options) = c_try!(inputs_result);
    let batch = match observables_emission_media_batch_at_j2000_s(
        source, &sats, &epochs, receiver, options,
    ) {
        Ok(batch) => batch,
        Err(err) => return map_observables_error(fn_name, err),
    };
    write_emission_media_batch(
        fn_name,
        &batch,
        count,
        out_positions_ecef_m,
        out_has_positions,
        out_clocks_s,
        out_has_clocks_s,
        out_ionosphere_slant_delays_m,
        out_has_ionosphere_slant_delays_m,
        out_troposphere_delays_m,
        out_has_troposphere_delays_m,
        out_statuses,
        out_result_statuses,
    )
}

unsafe fn emission_media_options_v2_from_c<'a>(
    fn_name: &str,
    options: *const SidereonEmissionMediaOptionsV2,
) -> Result<EmissionMediaBatchOptions<'a>, SidereonStatus> {
    let Some(opts) = options.as_ref() else {
        return Ok(EmissionMediaBatchOptions::default());
    };
    if opts.abi_version != SIDEREON_EMISSION_MEDIA_OPTIONS_V2_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonEmissionMediaOptionsV2 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let troposphere = if opts.troposphere_enabled {
        let met = emission_met_from_c(fn_name, &opts.met)?;
        let mapping = crate::tropo::tropo_mapping_model_from_c(
            fn_name,
            opts.tropo_mapping_model,
            opts.tropo_vmf1_ah,
            opts.tropo_vmf1_aw,
        )?;
        Some(ObservableTroposphereCorrection { met, mapping })
    } else {
        None
    };

    let ionosphere = match opts.ionosphere_kind {
        v if v == SidereonObservableIonosphereKind::None as u32 => None,
        v if v == SidereonObservableIonosphereKind::BroadcastKlobuchar as u32 => {
            Some(ObservableIonosphereCorrection::Broadcast(
                sidereon_core::atmosphere::IonoModel::Klobuchar(KlobucharParams {
                    alpha: opts.klobuchar_alpha,
                    beta: opts.klobuchar_beta,
                }),
            ))
        }
        v if v == SidereonObservableIonosphereKind::BroadcastGalileoNequickG as u32 => {
            Some(ObservableIonosphereCorrection::Broadcast(
                sidereon_core::atmosphere::IonoModel::GalileoNequickG(GalileoNequickCoeffs {
                    ai0: opts.galileo_nequick_ai0,
                    ai1: opts.galileo_nequick_ai1,
                    ai2: opts.galileo_nequick_ai2,
                }),
            ))
        }
        v if v == SidereonObservableIonosphereKind::Ionex as u32 => {
            let ionex = require_ref(opts.ionex, fn_name, "options.ionex")?;
            Some(ObservableIonosphereCorrection::Ionex(&ionex.inner))
        }
        v if v == SidereonObservableIonosphereKind::IonexWithPolicy as u32 => {
            let ionex = require_ref(opts.ionex, fn_name, "options.ionex")?;
            let policy = super::ionex::ionex_slant_policy_from_c(fn_name, opts.ionex_policy)?;
            Some(ObservableIonosphereCorrection::IonexWithPolicy(
                &ionex.inner,
                policy,
            ))
        }
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonObservableIonosphereKind {other}"
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
    };

    let media = ObservableMediaOptions::default()
        .with_troposphere(troposphere)
        .with_ionosphere(ionosphere);

    Ok(EmissionMediaBatchOptions::default()
        .with_carrier_hz(opts.carrier_hz)
        .with_media(media)
        .with_min_elevation_rad(opts.min_elevation_enabled.then_some(opts.min_elevation_rad)))
}

fn emission_met_from_c(fn_name: &str, met: &SidereonMet) -> Result<Met, SidereonStatus> {
    Met::new(met.pressure_hpa, met.temperature_k, met.relative_humidity).map_err(|err| {
        set_last_error(format!("{fn_name}: {err}"));
        SidereonStatus::InvalidArgument
    })
}

/// Give every writable row the values of a refused call.
#[allow(clippy::too_many_arguments)]
unsafe fn reset_emission_media_outputs(
    count: usize,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) {
    if count > crate::MAX_POSITION_ROWS {
        return;
    }
    for idx in 0..count {
        let base = idx * 3;
        if !out_positions_ecef_m.is_null() {
            for axis in 0..3 {
                out_positions_ecef_m.add(base + axis).write(f64::NAN);
            }
        }
        if !out_has_positions.is_null() {
            out_has_positions.add(idx).write(false);
        }
        if !out_clocks_s.is_null() {
            out_clocks_s.add(idx).write(0.0);
        }
        if !out_has_clocks_s.is_null() {
            out_has_clocks_s.add(idx).write(false);
        }
        if !out_ionosphere_slant_delays_m.is_null() {
            out_ionosphere_slant_delays_m.add(idx).write(0.0);
        }
        if !out_has_ionosphere_slant_delays_m.is_null() {
            out_has_ionosphere_slant_delays_m.add(idx).write(false);
        }
        if !out_troposphere_delays_m.is_null() {
            out_troposphere_delays_m.add(idx).write(0.0);
        }
        if !out_has_troposphere_delays_m.is_null() {
            out_has_troposphere_delays_m.add(idx).write(false);
        }
        if !out_statuses.is_null() {
            out_statuses
                .add(idx)
                .write(SidereonEmissionMediaStatus::Error);
        }
        if !out_result_statuses.is_null() {
            out_result_statuses
                .add(idx)
                .write(SidereonStatus::InvalidArgument);
        }
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn initialize_emission_media_outputs(
    fn_name: &str,
    count: usize,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> Result<(), SidereonStatus> {
    let position_values = checked_position_output_count(fn_name, count)?;
    if out_positions_ecef_m.is_null()
        || out_has_positions.is_null()
        || out_clocks_s.is_null()
        || out_has_clocks_s.is_null()
        || out_ionosphere_slant_delays_m.is_null()
        || out_has_ionosphere_slant_delays_m.is_null()
        || out_troposphere_delays_m.is_null()
        || out_has_troposphere_delays_m.is_null()
        || out_statuses.is_null()
        || out_result_statuses.is_null()
    {
        reset_emission_media_outputs(
            count,
            out_positions_ecef_m,
            out_has_positions,
            out_clocks_s,
            out_has_clocks_s,
            out_ionosphere_slant_delays_m,
            out_has_ionosphere_slant_delays_m,
            out_troposphere_delays_m,
            out_has_troposphere_delays_m,
            out_statuses,
            out_result_statuses,
        );
    }
    require_out_array(
        out_positions_ecef_m,
        position_values,
        fn_name,
        "out_positions_ecef_m",
    )?;
    require_out_array(out_has_positions, count, fn_name, "out_has_positions")?;
    require_out_array(out_clocks_s, count, fn_name, "out_clocks_s")?;
    require_out_array(out_has_clocks_s, count, fn_name, "out_has_clocks_s")?;
    require_out_array(
        out_ionosphere_slant_delays_m,
        count,
        fn_name,
        "out_ionosphere_slant_delays_m",
    )?;
    require_out_array(
        out_has_ionosphere_slant_delays_m,
        count,
        fn_name,
        "out_has_ionosphere_slant_delays_m",
    )?;
    require_out_array(
        out_troposphere_delays_m,
        count,
        fn_name,
        "out_troposphere_delays_m",
    )?;
    require_out_array(
        out_has_troposphere_delays_m,
        count,
        fn_name,
        "out_has_troposphere_delays_m",
    )?;
    require_out_array(out_statuses, count, fn_name, "out_statuses")?;
    require_out_array(out_result_statuses, count, fn_name, "out_result_statuses")?;

    if count != 0 {
        let outputs = [
            Some((
                checked_output_range(
                    fn_name,
                    out_positions_ecef_m,
                    position_values,
                    "out_positions_ecef_m",
                )?,
                "out_positions_ecef_m",
            )),
            Some((
                checked_output_range(fn_name, out_has_positions, count, "out_has_positions")?,
                "out_has_positions",
            )),
            Some((
                checked_output_range(fn_name, out_clocks_s, count, "out_clocks_s")?,
                "out_clocks_s",
            )),
            Some((
                checked_output_range(fn_name, out_has_clocks_s, count, "out_has_clocks_s")?,
                "out_has_clocks_s",
            )),
            Some((
                checked_output_range(
                    fn_name,
                    out_ionosphere_slant_delays_m,
                    count,
                    "out_ionosphere_slant_delays_m",
                )?,
                "out_ionosphere_slant_delays_m",
            )),
            Some((
                checked_output_range(
                    fn_name,
                    out_has_ionosphere_slant_delays_m,
                    count,
                    "out_has_ionosphere_slant_delays_m",
                )?,
                "out_has_ionosphere_slant_delays_m",
            )),
            Some((
                checked_output_range(
                    fn_name,
                    out_troposphere_delays_m,
                    count,
                    "out_troposphere_delays_m",
                )?,
                "out_troposphere_delays_m",
            )),
            Some((
                checked_output_range(
                    fn_name,
                    out_has_troposphere_delays_m,
                    count,
                    "out_has_troposphere_delays_m",
                )?,
                "out_has_troposphere_delays_m",
            )),
            Some((
                checked_output_range(fn_name, out_statuses, count, "out_statuses")?,
                "out_statuses",
            )),
            Some((
                checked_output_range(fn_name, out_result_statuses, count, "out_result_statuses")?,
                "out_result_statuses",
            )),
        ];
        reject_overlapping_optional_outputs(fn_name, &outputs)?;
    }

    reset_emission_media_outputs(
        count,
        out_positions_ecef_m,
        out_has_positions,
        out_clocks_s,
        out_has_clocks_s,
        out_ionosphere_slant_delays_m,
        out_has_ionosphere_slant_delays_m,
        out_troposphere_delays_m,
        out_has_troposphere_delays_m,
        out_statuses,
        out_result_statuses,
    );
    Ok(())
}

fn emission_media_status_to_c(status: EmissionMediaStatus) -> SidereonEmissionMediaStatus {
    match status {
        EmissionMediaStatus::Valid => SidereonEmissionMediaStatus::Valid,
        EmissionMediaStatus::Gap => SidereonEmissionMediaStatus::Gap,
        EmissionMediaStatus::BelowElevationCutoff => {
            SidereonEmissionMediaStatus::BelowElevationCutoff
        }
        EmissionMediaStatus::Error => SidereonEmissionMediaStatus::Error,
    }
}

fn emission_media_result_status(
    status: EmissionMediaStatus,
    error: &Option<ObservablesError>,
) -> SidereonStatus {
    match status {
        EmissionMediaStatus::Valid | EmissionMediaStatus::BelowElevationCutoff => {
            SidereonStatus::Ok
        }
        EmissionMediaStatus::Gap => SidereonStatus::Solve,
        EmissionMediaStatus::Error => error
            .as_ref()
            .map(observable_error_status)
            .unwrap_or(SidereonStatus::Solve),
    }
}

fn observable_error_status(error: &ObservablesError) -> SidereonStatus {
    match error {
        ObservablesError::Ephemeris(CoreError::Ut1OutsideCoverage(_)) => {
            SidereonStatus::Ut1OutsideCoverage
        }
        ObservablesError::InvalidInput { .. }
        | ObservablesError::Media(_)
        | ObservablesError::Ephemeris(CoreError::InvalidInput(_))
        | ObservablesError::Ephemeris(CoreError::MissingBroadcastGroupDelay(_)) => {
            SidereonStatus::InvalidArgument
        }
        ObservablesError::NoEphemeris | ObservablesError::Ephemeris(_) => SidereonStatus::Solve,
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn write_emission_media_batch(
    fn_name: &str,
    batch: &EmissionMediaBatch,
    count: usize,
    out_positions_ecef_m: *mut f64,
    out_has_positions: *mut bool,
    out_clocks_s: *mut f64,
    out_has_clocks_s: *mut bool,
    out_ionosphere_slant_delays_m: *mut f64,
    out_has_ionosphere_slant_delays_m: *mut bool,
    out_troposphere_delays_m: *mut f64,
    out_has_troposphere_delays_m: *mut bool,
    out_statuses: *mut SidereonEmissionMediaStatus,
    out_result_statuses: *mut SidereonStatus,
) -> SidereonStatus {
    if batch.len() != count {
        set_last_error(format!(
            "{fn_name}: core returned {} emission rows for {count} inputs",
            batch.len()
        ));
        return SidereonStatus::Solve;
    }
    for idx in 0..count {
        if let Some(position) = batch.positions_ecef_m[idx] {
            let base = idx * 3;
            for (axis, value) in position.iter().enumerate() {
                out_positions_ecef_m.add(base + axis).write(*value);
            }
            out_has_positions.add(idx).write(true);
        }
        if let Some(clock_s) = batch.clocks_s[idx] {
            out_clocks_s.add(idx).write(clock_s);
            out_has_clocks_s.add(idx).write(true);
        }
        if let Some(delay_m) = batch.ionosphere_slant_delays_m[idx] {
            out_ionosphere_slant_delays_m.add(idx).write(delay_m);
            out_has_ionosphere_slant_delays_m.add(idx).write(true);
        }
        if let Some(delay_m) = batch.troposphere_delays_m[idx] {
            out_troposphere_delays_m.add(idx).write(delay_m);
            out_has_troposphere_delays_m.add(idx).write(true);
        }
        let status = batch.statuses[idx];
        out_statuses
            .add(idx)
            .write(emission_media_status_to_c(status));
        let result_status = emission_media_result_status(status, &batch.element_errors[idx]);
        if let Some(error) = &batch.element_errors[idx] {
            crate::engine_error::record_observable_row_error(fn_name, idx, result_status, error);
        }
        out_result_statuses.add(idx).write(result_status);
    }
    SidereonStatus::Ok
}

// ===========================================================================
// Batch observable prediction and media-corrected batch prediction
// ===========================================================================

/// ABI version for `SidereonMediaPredictOptionsV1`.
pub const SIDEREON_MEDIA_PREDICT_OPTIONS_V1_ABI: u32 = 1;

/// Ionosphere model selector for `SidereonMediaPredictOptionsV1`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonObservableIonosphereKind {
    /// Disable ionospheric group delay.
    None = 0,
    /// Broadcast GPS Klobuchar model (`klobuchar_alpha` / `klobuchar_beta`).
    BroadcastKlobuchar = 1,
    /// Broadcast compact Galileo NeQuick-G model (`galileo_nequick_ai0..ai2`).
    BroadcastGalileoNequickG = 2,
    /// Parsed IONEX grid evaluated under the engine default slant policy.
    Ionex = 3,
    /// Parsed IONEX grid evaluated under explicit `ionex_policy`.
    IonexWithPolicy = 4,
}

/// Media delays applied to a predicted tracking observable, mirroring
/// `sidereon_core::observables::AppliedMediaCorrections`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAppliedMediaCorrections {
    /// Slant tropospheric delay in meters.
    pub troposphere_m: f64,
    /// Ionospheric group delay in meters on the requested carrier.
    pub ionosphere_m: f64,
    /// Sum of troposphere and ionosphere delays in meters.
    pub total_m: f64,
}

/// Predicted observables together with a media-corrected range, mirroring
/// `sidereon_core::observables::MediaPredictedObservables`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMediaPredictedObservables {
    /// Geometry, range-rate, Doppler, clock, and sky position prediction.
    pub prediction: SidereonPredictedObservables,
    /// Range after adding the selected media delays, meters.
    pub range_m: f64,
    /// Media delays applied to `range_m`.
    pub media: SidereonAppliedMediaCorrections,
}

/// Versioned options for media-corrected batch observable prediction.
/// Initialize with `sidereon_media_predict_options_v1_init`.
///
/// Fields belonging to an inactive troposphere or ionosphere mode are not read
/// or validated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMediaPredictOptionsV1 {
    /// ABI version; must be `SIDEREON_MEDIA_PREDICT_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// Geometry, light-time, Sagnac, and carrier prediction options.
    pub prediction: SidereonObservablesOptions,
    /// Enable Saastamoinen slant troposphere correction.
    pub troposphere_enabled: bool,
    /// Surface meteorology; read only when `troposphere_enabled` is true.
    pub met: SidereonMet,
    /// `SidereonTropoMappingModel` code; read only when `troposphere_enabled` is true.
    pub tropo_mapping_model: u32,
    /// Site-wise VMF1 hydrostatic `a` coefficient; read only when
    /// `troposphere_enabled` is true and `tropo_mapping_model == Vmf1`.
    pub tropo_vmf1_ah: f64,
    /// Site-wise VMF1 wet `a` coefficient; read only when
    /// `troposphere_enabled` is true and `tropo_mapping_model == Vmf1`.
    pub tropo_vmf1_aw: f64,
    /// `SidereonObservableIonosphereKind` code.
    pub ionosphere_kind: u32,
    /// GPS Klobuchar alpha coefficients `a0..a3`; read only when
    /// `ionosphere_kind == BroadcastKlobuchar`.
    pub klobuchar_alpha: [f64; 4],
    /// GPS Klobuchar beta coefficients `b0..b3`; read only when
    /// `ionosphere_kind == BroadcastKlobuchar`.
    pub klobuchar_beta: [f64; 4],
    /// Galileo NeQuick-G `ai0` coefficient; read only when
    /// `ionosphere_kind == BroadcastGalileoNequickG`.
    pub galileo_nequick_ai0: f64,
    /// Galileo NeQuick-G `ai1` coefficient; read only when
    /// `ionosphere_kind == BroadcastGalileoNequickG`.
    pub galileo_nequick_ai1: f64,
    /// Galileo NeQuick-G `ai2` coefficient; read only when
    /// `ionosphere_kind == BroadcastGalileoNequickG`.
    pub galileo_nequick_ai2: f64,
    /// Live `SidereonIonex` handle; read only when `ionosphere_kind` is
    /// `Ionex` or `IonexWithPolicy`.
    pub ionex: *const SidereonIonex,
    /// Coverage, missing-node, and mapping policy; read only when
    /// `ionosphere_kind == IonexWithPolicy`.
    pub ionex_policy: SidereonIonexSlantPolicy,
}

fn zero_media_predicted_observables() -> SidereonMediaPredictedObservables {
    SidereonMediaPredictedObservables {
        prediction: zero_predicted_observables(),
        range_m: 0.0,
        media: SidereonAppliedMediaCorrections {
            troposphere_m: 0.0,
            ionosphere_m: 0.0,
            total_m: 0.0,
        },
    }
}

fn media_predicted_observables_to_c(
    obs: &MediaPredictedObservables,
) -> SidereonMediaPredictedObservables {
    SidereonMediaPredictedObservables {
        prediction: predicted_observables_to_c(&obs.prediction),
        range_m: obs.range_m,
        media: SidereonAppliedMediaCorrections {
            troposphere_m: obs.media.troposphere_m,
            ionosphere_m: obs.media.ionosphere_m,
            total_m: obs.media.total_m,
        },
    }
}

unsafe fn media_predict_options_from_c<'a>(
    fn_name: &str,
    options: *const SidereonMediaPredictOptionsV1,
) -> Result<MediaPredictOptions<'a>, SidereonStatus> {
    let Some(opts) = options.as_ref() else {
        return Ok(MediaPredictOptions::default());
    };
    if opts.abi_version != SIDEREON_MEDIA_PREDICT_OPTIONS_V1_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonMediaPredictOptionsV1 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    let prediction = PredictOptions::default()
        .with_carrier_hz(opts.prediction.carrier_hz)
        .with_light_time(opts.prediction.light_time)
        .with_sagnac(opts.prediction.sagnac);

    let troposphere = if opts.troposphere_enabled {
        let met = emission_met_from_c(fn_name, &opts.met)?;
        let mapping = match opts.tropo_mapping_model {
            v if v == SidereonTropoMappingModel::Niell as u32 => MappingModel::Niell,
            v if v == SidereonTropoMappingModel::Vmf1 as u32 => MappingModel::Vmf1 {
                ah: opts.tropo_vmf1_ah,
                aw: opts.tropo_vmf1_aw,
            },
            other => {
                set_last_error(format!(
                    "{fn_name}: unknown SidereonTropoMappingModel {other}"
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
        };
        Some(ObservableTroposphereCorrection { met, mapping })
    } else {
        None
    };

    let ionosphere = match opts.ionosphere_kind {
        v if v == SidereonObservableIonosphereKind::None as u32 => None,
        v if v == SidereonObservableIonosphereKind::BroadcastKlobuchar as u32 => {
            Some(ObservableIonosphereCorrection::Broadcast(
                sidereon_core::atmosphere::IonoModel::Klobuchar(KlobucharParams {
                    alpha: opts.klobuchar_alpha,
                    beta: opts.klobuchar_beta,
                }),
            ))
        }
        v if v == SidereonObservableIonosphereKind::BroadcastGalileoNequickG as u32 => {
            Some(ObservableIonosphereCorrection::Broadcast(
                sidereon_core::atmosphere::IonoModel::GalileoNequickG(GalileoNequickCoeffs {
                    ai0: opts.galileo_nequick_ai0,
                    ai1: opts.galileo_nequick_ai1,
                    ai2: opts.galileo_nequick_ai2,
                }),
            ))
        }
        v if v == SidereonObservableIonosphereKind::Ionex as u32 => {
            let ionex = require_ref(opts.ionex, fn_name, "options.ionex")?;
            Some(ObservableIonosphereCorrection::Ionex(&ionex.inner))
        }
        v if v == SidereonObservableIonosphereKind::IonexWithPolicy as u32 => {
            let ionex = require_ref(opts.ionex, fn_name, "options.ionex")?;
            let policy = super::ionex::ionex_slant_policy_from_c(fn_name, opts.ionex_policy)?;
            Some(ObservableIonosphereCorrection::IonexWithPolicy(
                &ionex.inner,
                policy,
            ))
        }
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonObservableIonosphereKind {other}"
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
    };

    let media = ObservableMediaOptions::default()
        .with_troposphere(troposphere)
        .with_ionosphere(ionosphere);

    Ok(MediaPredictOptions::default()
        .with_prediction(prediction)
        .with_media(media))
}

/// Populate `*out_options` with engine defaults for media-corrected batch
/// observable prediction (L1 carrier, light-time and Sagnac enabled, media
/// corrections disabled).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_media_predict_options_v1_init(
    out_options: *mut SidereonMediaPredictOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_media_predict_options_v1_init";
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        let defaults = PredictOptions::default();
        let met = SurfaceMet::default();
        *out_options = SidereonMediaPredictOptionsV1 {
            abi_version: SIDEREON_MEDIA_PREDICT_OPTIONS_V1_ABI,
            prediction: SidereonObservablesOptions {
                carrier_hz: defaults.carrier_hz,
                light_time: defaults.light_time,
                sagnac: defaults.sagnac,
            },
            troposphere_enabled: false,
            met: SidereonMet {
                pressure_hpa: met.pressure_hpa,
                temperature_k: met.temperature_k,
                relative_humidity: met.relative_humidity,
            },
            tropo_mapping_model: SidereonTropoMappingModel::Niell as u32,
            tropo_vmf1_ah: 0.0,
            tropo_vmf1_aw: 0.0,
            ionosphere_kind: SidereonObservableIonosphereKind::None as u32,
            klobuchar_alpha: [0.0; 4],
            klobuchar_beta: [0.0; 4],
            galileo_nequick_ai0: 0.0,
            galileo_nequick_ai1: 0.0,
            galileo_nequick_ai2: 0.0,
            ionex: ptr::null(),
            ionex_policy: sidereon_ionex_slant_policy_default(),
        };
        SidereonStatus::Ok
    })
}

pub(crate) unsafe fn predict_batch_common(
    fn_name: &str,
    source: &dyn ObservableEphemerisSource,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonObservablesOptions,
    out: *mut SidereonPredictedObservables,
    out_ok: *mut bool,
) -> SidereonStatus {
    let raw = c_try!(require_slice(requests, count, fn_name, "requests"));
    c_try!(require_out_array(out, count, fn_name, "out"));
    c_try!(require_out_array(out_ok, count, fn_name, "out_ok"));
    if count != 0 {
        let out_range = c_try!(checked_output_range(fn_name, out, count, "out"));
        let ok_range = c_try!(checked_output_range(fn_name, out_ok, count, "out_ok"));
        c_try!(reject_overlapping_outputs(
            fn_name, out_range, ok_range, "out", "out_ok"
        ));
    }
    let opts = c_try!(predict_options_from_c(fn_name, options));
    let parsed = c_try!(predict_requests_from_c(fn_name, raw));
    let results = core_predict_batch(source, &parsed, opts);
    for (idx, result) in results.iter().enumerate() {
        match result {
            Ok(obs) => {
                out.add(idx).write(predicted_observables_to_c(obs));
                out_ok.add(idx).write(true);
            }
            Err(err) => {
                out.add(idx).write(zero_predicted_observables());
                out_ok.add(idx).write(false);
                crate::engine_error::record_observable_row_error(
                    fn_name,
                    idx,
                    observable_error_status(err),
                    err,
                );
            }
        }
    }
    SidereonStatus::Ok
}

pub(crate) unsafe fn predict_batch_with_media_common(
    fn_name: &str,
    source: &dyn ObservableEphemerisSource,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonMediaPredictOptionsV1,
    out: *mut SidereonMediaPredictedObservables,
    out_ok: *mut bool,
) -> SidereonStatus {
    let raw = c_try!(require_slice(requests, count, fn_name, "requests"));
    c_try!(require_out_array(out, count, fn_name, "out"));
    c_try!(require_out_array(out_ok, count, fn_name, "out_ok"));
    if count != 0 {
        let out_range = c_try!(checked_output_range(fn_name, out, count, "out"));
        let ok_range = c_try!(checked_output_range(fn_name, out_ok, count, "out_ok"));
        c_try!(reject_overlapping_outputs(
            fn_name, out_range, ok_range, "out", "out_ok"
        ));
    }
    let opts = c_try!(media_predict_options_from_c(fn_name, options));
    let parsed = c_try!(predict_requests_from_c(fn_name, raw));
    let results = core_predict_batch_with_media(source, &parsed, opts);
    for (idx, result) in results.iter().enumerate() {
        match result {
            Ok(obs) => {
                out.add(idx).write(media_predicted_observables_to_c(obs));
                out_ok.add(idx).write(true);
            }
            Err(err) => {
                out.add(idx).write(zero_media_predicted_observables());
                out_ok.add(idx).write(false);
                crate::engine_error::record_observable_row_error(
                    fn_name,
                    idx,
                    observable_error_status(err),
                    err,
                );
            }
        }
    }
    SidereonStatus::Ok
}

/// Predict media-corrected observables for many `(satellite, receiver, epoch)`
/// requests from a loaded SP3 product in one call. Delegates to
/// `sidereon_core::observables::predict_batch_with_media`.
///
/// `out` and `out_ok` are caller-owned arrays of `count` entries: `out[i]`
/// holds the media-corrected observables for `requests[i]` when `out_ok[i]` is
/// true. A per-request failure sets `out_ok[i]` false, zeroes `out[i]`, and
/// records the structured `Observables` row error retrievable via
/// `sidereon_observable_row_errors_snapshot`. `options` may be NULL for engine
/// defaults (media disabled).
///
/// Safety: `sp3` must be a live handle; `requests` must point to `count`
/// entries; `out` and `out_ok` must point to disjoint writable arrays of
/// `count` entries (or be NULL when `count` is 0); `options` must be NULL or
/// point to a `SidereonMediaPredictOptionsV1`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_observables_batch_with_media(
    sp3: *const SidereonSp3,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonMediaPredictOptionsV1,
    out: *mut SidereonMediaPredictedObservables,
    out_ok: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_observables_batch_with_media";
    clear_outputs!(
        [out => count, out_ok => count],
        [sp3, requests => count, options],
        [crate::media_ranges(options)]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        predict_batch_with_media_common(OP, &sp3.inner, requests, count, options, out, out_ok)
    })
}

/// Predict media-corrected observables for many `(satellite, receiver, epoch)`
/// requests from a loaded broadcast ephemeris source in one call. Delegates to
/// `sidereon_core::observables::predict_batch_with_media`.
///
/// Same per-request `out` / `out_ok` and row-error contract as
/// `sidereon_sp3_observables_batch_with_media`. `options` may be NULL for
/// engine defaults (media disabled).
///
/// Safety: `broadcast` must be a live handle; `requests` must point to `count`
/// entries; `out` and `out_ok` must point to disjoint writable arrays of
/// `count` entries (or be NULL when `count` is 0); `options` must be NULL or
/// point to a `SidereonMediaPredictOptionsV1`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_observables_batch_with_media(
    broadcast: *const SidereonBroadcastEphemeris,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonMediaPredictOptionsV1,
    out: *mut SidereonMediaPredictedObservables,
    out_ok: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_observables_batch_with_media";
    clear_outputs!(
        [out => count, out_ok => count],
        [broadcast, requests => count, options],
        [crate::media_ranges(options)]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        predict_batch_with_media_common(
            OP,
            broadcast.inner.as_ref(),
            requests,
            count,
            options,
            out,
            out_ok,
        )
    })
}

struct BatchPredictVisitor {
    fn_name: &'static str,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonObservablesOptions,
    out: *mut SidereonPredictedObservables,
    out_ok: *mut bool,
}

impl crate::ephemeris_source::ObservableSourceVisitor<SidereonStatus> for BatchPredictVisitor {
    fn visit<S>(self, source: &S) -> SidereonStatus
    where
        S: sidereon_core::positioning::EphemerisSource + ObservableEphemerisSource,
    {
        unsafe {
            predict_batch_common(
                self.fn_name,
                source,
                self.requests,
                self.count,
                self.options,
                self.out,
                self.out_ok,
            )
        }
    }
}

struct BatchPredictMediaVisitor {
    fn_name: &'static str,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonMediaPredictOptionsV1,
    out: *mut SidereonMediaPredictedObservables,
    out_ok: *mut bool,
}

impl crate::ephemeris_source::ObservableSourceVisitor<SidereonStatus> for BatchPredictMediaVisitor {
    fn visit<S>(self, source: &S) -> SidereonStatus
    where
        S: sidereon_core::positioning::EphemerisSource + ObservableEphemerisSource,
    {
        unsafe {
            predict_batch_with_media_common(
                self.fn_name,
                source,
                self.requests,
                self.count,
                self.options,
                self.out,
                self.out_ok,
            )
        }
    }
}

/// Predict observables for many `(satellite, receiver, epoch)` requests from
/// any ephemeris source described by `SidereonEphemerisSourceRef` (SP3,
/// broadcast, precise interpolant, precise artifact, SBAS, or SSR). Delegates
/// to `sidereon_core::observables::predict_batch`.
///
/// Safety: `source` must point to a valid `SidereonEphemerisSourceRef` whose
/// borrowed handles remain live; `requests` must point to `count` entries;
/// `out` and `out_ok` must point to disjoint writable arrays of `count` entries
/// (or be NULL when `count` is 0); `options` may be NULL for engine defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_observables_batch(
    source: *const SidereonEphemerisSourceRef,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonObservablesOptions,
    out: *mut SidereonPredictedObservables,
    out_ok: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_observables_batch";
    clear_outputs!(
        [out => count, out_ok => count],
        [source, requests => count, options],
        [crate::source_ranges(source)]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        match crate::ephemeris_source::with_observable_ephemeris_source(
            OP,
            source,
            BatchPredictVisitor {
                fn_name: OP,
                requests,
                count,
                options,
                out,
                out_ok,
            },
        ) {
            Ok(status) => status,
            Err(status) => status,
        }
    })
}

/// Predict media-corrected observables for many `(satellite, receiver, epoch)`
/// requests from any ephemeris source described by `SidereonEphemerisSourceRef`
/// (SP3, broadcast, precise interpolant, precise artifact, SBAS, or SSR).
/// Delegates to `sidereon_core::observables::predict_batch_with_media`.
///
/// Safety: `source` must point to a valid `SidereonEphemerisSourceRef` whose
/// borrowed handles remain live; `requests` must point to `count` entries;
/// `out` and `out_ok` must point to disjoint writable arrays of `count` entries
/// (or be NULL when `count` is 0); `options` may be NULL for engine defaults.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_observables_batch_with_media(
    source: *const SidereonEphemerisSourceRef,
    requests: *const SidereonPredictRequest,
    count: usize,
    options: *const SidereonMediaPredictOptionsV1,
    out: *mut SidereonMediaPredictedObservables,
    out_ok: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_observables_batch_with_media";
    clear_outputs!(
        [out => count, out_ok => count],
        [source, requests => count, options],
        [crate::source_ranges(source), crate::media_ranges(options)]
    );
    crate::engine_error::observables_error_operation_boundary(OP, SidereonStatus::Panic, || {
        match crate::ephemeris_source::with_observable_ephemeris_source(
            OP,
            source,
            BatchPredictMediaVisitor {
                fn_name: OP,
                requests,
                count,
                options,
                out,
                out_ok,
            },
        ) {
            Ok(status) => status,
            Err(status) => status,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::mem::MaybeUninit;
    use std::path::PathBuf;

    fn fixture_sp3() -> Sp3 {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
        let bytes = fs::read(path).expect("read SP3 fixture");
        Sp3::parse(&bytes).expect("parse SP3")
    }

    fn assert_same_bits(got: f64, want: f64) {
        assert_eq!(got.to_bits(), want.to_bits(), "got {got:e}, want {want:e}");
    }

    fn last_error_message() -> String {
        let needed = unsafe { sidereon_last_error_message(ptr::null_mut(), 0) };
        let mut buffer = vec![0 as c_char; needed + 1];
        unsafe {
            sidereon_last_error_message(buffer.as_mut_ptr(), buffer.len());
            CStr::from_ptr(buffer.as_ptr())
                .to_str()
                .expect("valid error message")
                .to_owned()
        }
    }

    #[test]
    fn emission_media_batch_matches_core_reference() {
        let sp3 = fixture_sp3();
        let receiver = [6_378_137.0, 0.0, 0.0];
        let epoch = 646_272_000.0;
        let met = Met::new(1013.25, 288.15, 0.5).expect("valid met");
        let mut media = ObservableMediaOptions::default();
        media.troposphere = Some(ObservableTroposphereCorrection {
            met,
            mapping: MappingModel::Niell,
        });
        media.ionosphere = None;

        let mut options = EmissionMediaBatchOptions::default();
        options.carrier_hz = sidereon_core::constants::F_L1_HZ;
        options.media = media;
        options.min_elevation_rad = None;

        let mut satellites = Vec::new();
        for sat in sp3
            .satellites()
            .iter()
            .copied()
            .filter(|sat| sat.system == GnssSystem::Gps)
        {
            let batch = observables_emission_media_batch_at_j2000_s(
                &sp3,
                &[sat],
                &[epoch],
                receiver,
                options,
            )
            .expect("core emission probe");
            if batch.statuses[0] == EmissionMediaStatus::Valid
                && batch.positions_ecef_m[0].is_some()
                && batch.troposphere_delays_m[0].is_some()
            {
                satellites.push(sat);
            }
            if satellites.len() == 3 {
                break;
            }
        }
        assert_eq!(satellites.len(), 3);
        let gap_sat = satellites[0];
        satellites.push(gap_sat);
        satellites.push(GnssSatelliteId::new(GnssSystem::Gps, 99).expect("valid G99 token"));
        let epochs = [
            epoch,
            epoch + 300.0,
            epoch + 600.0,
            epoch + 10_000_000.0,
            epoch,
        ];
        let expected = observables_emission_media_batch_at_j2000_s(
            &sp3,
            &satellites,
            &epochs,
            receiver,
            options,
        )
        .expect("core emission batch");

        let sp3_handle = Box::into_raw(Box::new(SidereonSp3 { inner: sp3 }));
        let sat_tokens = satellites
            .iter()
            .map(|sat| CString::new(sat.to_string()).expect("sat token"))
            .collect::<Vec<_>>();
        let sat_ptrs = sat_tokens
            .iter()
            .map(|token| token.as_ptr())
            .collect::<Vec<_>>();
        let c_options = SidereonEmissionMediaOptions {
            carrier_hz: sidereon_core::constants::F_L1_HZ,
            min_elevation_enabled: false,
            min_elevation_rad: 0.0,
            troposphere_enabled: true,
            met: SidereonMet {
                pressure_hpa: met.pressure_hpa,
                temperature_k: met.temperature_k,
                relative_humidity: met.relative_humidity,
            },
            ionex: ptr::null(),
            ionex_policy_enabled: false,
            ionex_policy: sidereon_ionex_slant_policy_default(),
        };
        let count = satellites.len();
        let mut positions = vec![0.0; count * 3];
        let mut has_positions = vec![false; count];
        let mut clocks = vec![0.0; count];
        let mut has_clocks = vec![false; count];
        let mut iono = vec![0.0; count];
        let mut has_iono = vec![false; count];
        let mut tropo = vec![0.0; count];
        let mut has_tropo = vec![false; count];
        let mut statuses = vec![SidereonEmissionMediaStatus::Error; count];
        let mut result_statuses = vec![SidereonStatus::Panic; count];

        let status = unsafe {
            sidereon_sp3_emission_media_batch_at_j2000_s(
                sp3_handle,
                sat_ptrs.as_ptr(),
                epochs.as_ptr(),
                count,
                receiver.as_ptr(),
                &c_options,
                positions.as_mut_ptr(),
                has_positions.as_mut_ptr(),
                clocks.as_mut_ptr(),
                has_clocks.as_mut_ptr(),
                iono.as_mut_ptr(),
                has_iono.as_mut_ptr(),
                tropo.as_mut_ptr(),
                has_tropo.as_mut_ptr(),
                statuses.as_mut_ptr(),
                result_statuses.as_mut_ptr(),
            )
        };
        assert_eq!(status, SidereonStatus::Ok);

        for idx in 0..count {
            assert_eq!(
                statuses[idx],
                emission_media_status_to_c(expected.statuses[idx])
            );
            assert_eq!(
                result_statuses[idx],
                emission_media_result_status(expected.statuses[idx], &expected.element_errors[idx])
            );
            assert_eq!(has_positions[idx], expected.positions_ecef_m[idx].is_some());
            if let Some(position) = expected.positions_ecef_m[idx] {
                for axis in 0..3 {
                    assert_same_bits(positions[idx * 3 + axis], position[axis]);
                }
            }
            assert_eq!(has_clocks[idx], expected.clocks_s[idx].is_some());
            if let Some(clock) = expected.clocks_s[idx] {
                assert_same_bits(clocks[idx], clock);
            }
            assert_eq!(
                has_iono[idx],
                expected.ionosphere_slant_delays_m[idx].is_some()
            );
            assert_eq!(has_tropo[idx], expected.troposphere_delays_m[idx].is_some());
            if let Some(delay) = expected.troposphere_delays_m[idx] {
                assert_same_bits(tropo[idx], delay);
            }
        }

        let mut owned_row_errors = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_observable_row_errors_snapshot(&mut owned_row_errors) },
            SidereonStatus::Ok
        );
        assert!(!owned_row_errors.is_null());
        let mut row_error_count = usize::MAX;
        assert_eq!(
            unsafe { sidereon_observable_row_errors_count(owned_row_errors, &mut row_error_count) },
            SidereonStatus::Ok
        );
        let expected_row_errors = expected
            .element_errors
            .iter()
            .filter(|error| error.is_some())
            .count();
        assert_eq!(row_error_count, expected_row_errors);
        let unknown_row_index = expected
            .element_errors
            .iter()
            .position(|error| {
                matches!(
                    error,
                    Some(ObservablesError::Ephemeris(CoreError::UnknownSatellite(sat)))
                        if sat.to_string() == "G99"
                )
            })
            .expect("G99 has a core unknown-satellite error");
        let owned_index = expected
            .element_errors
            .iter()
            .take(unknown_row_index)
            .filter(|error| error.is_some())
            .count();
        let mut row_info = MaybeUninit::<SidereonObservableRowErrorInfo>::uninit();
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_info(
                    owned_row_errors,
                    owned_index,
                    row_info.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        let row_info = unsafe { row_info.assume_init() };
        assert_eq!(row_info.row_index, unknown_row_index);
        assert_eq!(row_info.status, SidereonStatus::Solve);

        let mut required = 0usize;
        let mut written = 0usize;
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_payload(
                    owned_row_errors,
                    owned_index,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 0);
        assert_eq!(required, row_info.payload_len);
        let mut canary = vec![0xA5; required - 1];
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_payload(
                    owned_row_errors,
                    owned_index,
                    canary.as_mut_ptr(),
                    canary.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(canary.iter().all(|byte| *byte == 0xA5));
        let mut payload = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_payload(
                    owned_row_errors,
                    owned_index,
                    payload.as_mut_ptr(),
                    payload.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, required);
        let payload: serde_json::Value = serde_json::from_slice(&payload).expect("JSON payload");
        assert_eq!(payload["schema_version"], 1);
        assert_eq!(payload["family"], "observables");
        assert_eq!(
            payload["operation"],
            "sidereon_sp3_emission_media_batch_at_j2000_s"
        );
        assert_eq!(payload["error"]["kind"], "ephemeris");
        assert_eq!(
            payload["error"]["fields"]["cause"]["kind"],
            "unknown_satellite"
        );
        assert_eq!(
            payload["error"]["fields"]["cause"]["fields"]["satellite_id"],
            "G99"
        );
        let expected_payload = payload.clone();

        assert_eq!(
            unsafe {
                sidereon_sp3_emission_media_batch_at_j2000_s(
                    sp3_handle,
                    sat_ptrs.as_ptr(),
                    epochs.as_ptr(),
                    count,
                    receiver.as_ptr(),
                    &c_options,
                    ptr::null_mut(),
                    has_positions.as_mut_ptr(),
                    clocks.as_mut_ptr(),
                    has_clocks.as_mut_ptr(),
                    iono.as_mut_ptr(),
                    has_iono.as_mut_ptr(),
                    tropo.as_mut_ptr(),
                    has_tropo.as_mut_ptr(),
                    statuses.as_mut_ptr(),
                    result_statuses.as_mut_ptr(),
                )
            },
            SidereonStatus::NullPointer
        );
        let mut cleared_engine_info = MaybeUninit::<SidereonEngineErrorInfo>::uninit();
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(cleared_engine_info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { cleared_engine_info.assume_init() }.family,
            SidereonEngineErrorFamily::None
        );
        let mut current_row_errors = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_observable_row_errors_snapshot(&mut current_row_errors) },
            SidereonStatus::Ok
        );
        let mut current_count = usize::MAX;
        assert_eq!(
            unsafe { sidereon_observable_row_errors_count(current_row_errors, &mut current_count) },
            SidereonStatus::Ok
        );
        assert_eq!(current_count, 0);
        unsafe { sidereon_observable_row_errors_free(current_row_errors) };

        let mut scalar_out = MaybeUninit::<SidereonPredictedObservables>::uninit();
        let g01 = CString::new(satellites[0].to_string()).expect("G01 token");
        assert_eq!(
            unsafe {
                sidereon_sp3_observables(
                    sp3_handle,
                    g01.as_ptr(),
                    receiver.as_ptr(),
                    epoch,
                    ptr::null(),
                    scalar_out.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        let mut stale_row_error_count = usize::MAX;
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_count(owned_row_errors, &mut stale_row_error_count)
            },
            SidereonStatus::Ok
        );
        assert_eq!(stale_row_error_count, expected_row_errors);
        current_row_errors = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_observable_row_errors_snapshot(&mut current_row_errors) },
            SidereonStatus::Ok
        );
        current_count = usize::MAX;
        assert_eq!(
            unsafe { sidereon_observable_row_errors_count(current_row_errors, &mut current_count) },
            SidereonStatus::Ok
        );
        assert_eq!(current_count, 0);
        unsafe { sidereon_observable_row_errors_free(current_row_errors) };
        unsafe { sidereon_sp3_free(sp3_handle) };

        // The owned snapshot remains readable after a subsequent success and
        // after freeing the source that produced the batch.
        let mut retained_info = MaybeUninit::<SidereonObservableRowErrorInfo>::uninit();
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_info(
                    owned_row_errors,
                    owned_index,
                    retained_info.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { retained_info.assume_init() }.row_index,
            unknown_row_index
        );
        let mut retained_bytes = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_payload(
                    owned_row_errors,
                    owned_index,
                    retained_bytes.as_mut_ptr(),
                    retained_bytes.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let retained_payload: serde_json::Value =
            serde_json::from_slice(&retained_bytes).expect("retained JSON payload");
        assert_eq!(retained_payload, expected_payload);

        let g99 = CString::new("G99").expect("G99 token");
        let mut error_out = MaybeUninit::<SidereonPredictedObservables>::uninit();
        let fresh_sp3 = Box::into_raw(Box::new(SidereonSp3 {
            inner: fixture_sp3(),
        }));

        let mut sample_written = 0usize;
        let mut sample_required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_sp3_ephemeris_sample(
                    fresh_sp3,
                    sat_ptrs.as_ptr(),
                    1,
                    epoch,
                    epoch,
                    0.0,
                    ptr::null_mut(),
                    0,
                    &mut sample_written,
                    &mut sample_required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let mut engine_info = MaybeUninit::<SidereonEngineErrorInfo>::uninit();
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(engine_info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { engine_info.assume_init() }.family,
            SidereonEngineErrorFamily::Observables
        );
        assert_eq!(
            last_error_message(),
            "sidereon_sp3_ephemeris_sample: invalid observable input step_s: not positive"
        );
        let mut payload_written = 0usize;
        let mut payload_required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    ptr::null_mut(),
                    0,
                    &mut payload_written,
                    &mut payload_required,
                )
            },
            SidereonStatus::Ok
        );
        let mut sample_error_payload = vec![0u8; payload_required];
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    sample_error_payload.as_mut_ptr(),
                    sample_error_payload.len(),
                    &mut payload_written,
                    &mut payload_required,
                )
            },
            SidereonStatus::Ok
        );
        let sample_error_payload: serde_json::Value =
            serde_json::from_slice(&sample_error_payload).expect("sample error JSON");
        assert_eq!(
            sample_error_payload,
            serde_json::json!({
                "schema_version": 1,
                "family": "observables",
                "operation": "sidereon_sp3_ephemeris_sample",
                "error": {
                    "kind": "invalid_input",
                    "fields": {"field": "step_s", "kind": "not_positive"}
                }
            })
        );

        let mut success_out = MaybeUninit::<SidereonPredictedObservables>::uninit();
        assert_eq!(
            unsafe {
                sidereon_sp3_observables(
                    fresh_sp3,
                    g01.as_ptr(),
                    receiver.as_ptr(),
                    epoch,
                    ptr::null(),
                    success_out.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(engine_info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { engine_info.assume_init() }.family,
            SidereonEngineErrorFamily::None
        );

        assert_eq!(
            unsafe {
                sidereon_sp3_observables(
                    fresh_sp3,
                    g99.as_ptr(),
                    receiver.as_ptr(),
                    epoch,
                    ptr::null(),
                    error_out.as_mut_ptr(),
                )
            },
            SidereonStatus::Solve
        );
        assert_eq!(
            last_error_message(),
            "sidereon_sp3_observables: unknown satellite: G99"
        );
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(engine_info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { engine_info.assume_init() }.family,
            SidereonEngineErrorFamily::Observables
        );
        assert_eq!(
            unsafe {
                sidereon_sp3_observables(
                    fresh_sp3,
                    g01.as_ptr(),
                    receiver.as_ptr(),
                    epoch,
                    ptr::null(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(engine_info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { engine_info.assume_init() }.family,
            SidereonEngineErrorFamily::None
        );
        unsafe {
            sidereon_sp3_free(fresh_sp3);
            sidereon_observable_row_errors_free(owned_row_errors);
        }
    }

    #[test]
    fn observable_state_batch_retains_owned_g99_row_error() {
        let sp3 = fixture_sp3();
        let g01 = GnssSatelliteId::new(GnssSystem::Gps, 1).expect("valid G01");
        let g99 = GnssSatelliteId::new(GnssSystem::Gps, 99).expect("valid G99");
        let epoch = 646_272_000.0;
        let expected_state = sp3
            .observable_state_at_j2000_s(g01, epoch)
            .expect("fixture contains G01 at the selected epoch");
        let sp3_handle = Box::into_raw(Box::new(SidereonSp3 { inner: sp3 }));
        let tokens = [
            CString::new(g01.to_string()).unwrap(),
            CString::new(g99.to_string()).unwrap(),
        ];
        let satellite_ptrs = [tokens[0].as_ptr(), tokens[1].as_ptr()];
        let epochs = [epoch, epoch];
        let mut positions = [0.0; 6];
        let mut clocks = [0.0; 2];
        let mut has_clocks = [false; 2];
        let mut element_statuses = [SidereonObservableStateElementStatus::Error; 2];
        let mut result_statuses = [SidereonStatus::Panic; 2];

        assert_eq!(
            unsafe {
                sidereon_sp3_observable_states_at_j2000_s(
                    sp3_handle,
                    satellite_ptrs.as_ptr(),
                    epochs.as_ptr(),
                    2,
                    positions.as_mut_ptr(),
                    clocks.as_mut_ptr(),
                    has_clocks.as_mut_ptr(),
                    element_statuses.as_mut_ptr(),
                    result_statuses.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            element_statuses[0],
            SidereonObservableStateElementStatus::Valid
        );
        assert_eq!(result_statuses[0], SidereonStatus::Ok);
        for (axis, position) in positions[..3].iter().enumerate() {
            assert_same_bits(*position, expected_state.position_ecef_m[axis]);
        }
        assert_eq!(has_clocks[0], expected_state.clock_s.is_some());
        if let Some(clock) = expected_state.clock_s {
            assert_same_bits(clocks[0], clock);
        }
        assert_eq!(
            element_statuses[1],
            SidereonObservableStateElementStatus::Gap
        );
        assert_eq!(result_statuses[1], SidereonStatus::Solve);
        assert!((3..6).all(|index| positions[index].is_nan()));
        assert!(!has_clocks[1]);

        let mut row_errors = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_observable_row_errors_snapshot(&mut row_errors) },
            SidereonStatus::Ok
        );
        let mut count = usize::MAX;
        assert_eq!(
            unsafe { sidereon_observable_row_errors_count(row_errors, &mut count) },
            SidereonStatus::Ok
        );
        assert_eq!(count, 1);
        let mut info = MaybeUninit::<SidereonObservableRowErrorInfo>::uninit();
        assert_eq!(
            unsafe { sidereon_observable_row_errors_info(row_errors, 0, info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let info = unsafe { info.assume_init() };
        assert_eq!(info.row_index, 1);
        assert_eq!(info.status, SidereonStatus::Solve);

        let mut written = 0usize;
        let mut required = 0usize;
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_payload(
                    row_errors,
                    0,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 0);
        assert_eq!(required, info.payload_len);
        let mut payload = vec![0u8; required];
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_payload(
                    row_errors,
                    0,
                    payload.as_mut_ptr(),
                    payload.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        let payload: serde_json::Value = serde_json::from_slice(&payload).expect("row JSON");
        assert_eq!(
            payload,
            serde_json::json!({
                "schema_version": 1,
                "family": "observables",
                "operation": "sidereon_sp3_observable_states_at_j2000_s",
                "error": {
                    "kind": "ephemeris",
                    "fields": {
                        "cause": {
                            "kind": "unknown_satellite",
                            "fields": {"satellite_id": "G99"}
                        }
                    }
                }
            })
        );

        let mut invalid_info = SidereonObservableRowErrorInfo {
            row_index: 77,
            status: SidereonStatus::Panic,
            payload_len: 99,
        };
        assert_eq!(
            unsafe { sidereon_observable_row_errors_info(row_errors, count, &mut invalid_info) },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(invalid_info.row_index, 0);
        assert_eq!(invalid_info.status, SidereonStatus::InvalidArgument);
        assert_eq!(invalid_info.payload_len, 0);
        let mut canary = [0xA5u8; 8];
        written = usize::MAX;
        required = usize::MAX;
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_payload(
                    row_errors,
                    count,
                    canary.as_mut_ptr(),
                    canary.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(canary, [0xA5; 8]);
        assert_eq!(written, 0);
        assert_eq!(required, 0);
        let mut count_after_invalid_queries = usize::MAX;
        assert_eq!(
            unsafe {
                sidereon_observable_row_errors_count(row_errors, &mut count_after_invalid_queries)
            },
            SidereonStatus::Ok
        );
        assert_eq!(count_after_invalid_queries, 1);

        unsafe {
            sidereon_sp3_free(sp3_handle);
            sidereon_observable_row_errors_free(ptr::null_mut());
            sidereon_observable_row_errors_free(row_errors);
        }
    }

    #[test]
    fn emission_media_options_carry_the_ionex_slant_policy() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/ionex/synthetic_2map_7x7.20i");
        let bytes = fs::read(path).expect("read IONEX fixture");
        let ionex = SidereonIonex {
            inner: Ionex::parse(&bytes).expect("parse IONEX"),
        };
        let mut c_options = unsafe {
            let mut options = std::mem::MaybeUninit::<SidereonEmissionMediaOptions>::uninit();
            assert_eq!(
                sidereon_emission_media_options_init(options.as_mut_ptr()),
                SidereonStatus::Ok
            );
            options.assume_init()
        };
        // The defaults leave the policy off, so the engine default applies.
        assert!(!c_options.ionex_policy_enabled);
        assert_eq!(
            c_options.ionex_policy,
            sidereon_ionex_slant_policy_default()
        );
        c_options.ionex = &ionex;

        let options = unsafe { emission_media_options_from_c("test", &c_options) }
            .expect("default IONEX options");
        assert!(matches!(
            options.media.ionosphere,
            Some(ObservableIonosphereCorrection::Ionex(_))
        ));

        c_options.ionex_policy_enabled = true;
        c_options.ionex_policy = sidereon_ionex_slant_policy_init(
            SidereonIonexCoveragePolicy::Hold as u32,
            SidereonIonexMissingNodePolicy::Renormalize as u32,
            SidereonIonexMappingPolicy::Declared as u32,
        );
        let options = unsafe { emission_media_options_from_c("test", &c_options) }
            .expect("explicit IONEX policy");
        match options.media.ionosphere {
            Some(ObservableIonosphereCorrection::IonexWithPolicy(_, policy)) => {
                assert_eq!(policy.coverage, IonexCoveragePolicy::Hold);
                assert_eq!(policy.missing_nodes, IonexMissingNodePolicy::Renormalize);
                assert_eq!(policy.mapping, IonexMappingPolicy::Declared);
            }
            _ => panic!("the enabled policy selects the policy-aware correction"),
        }

        // A tag the binding does not name fails the options, not a row.
        c_options.ionex_policy.mapping = 9;
        let refused = unsafe { emission_media_options_from_c("test", &c_options) };
        assert!(matches!(refused, Err(SidereonStatus::InvalidArgument)));
    }

    fn assert_predicted_observables_bitwise(
        got: &SidereonPredictedObservables,
        want: &PredictedObservables,
    ) {
        assert_same_bits(got.geometric_range_m, want.geometric_range_m);
        assert_same_bits(got.range_rate_m_s, want.range_rate_m_s);
        assert_same_bits(got.doppler_hz, want.doppler_hz);
        assert_eq!(got.has_sat_clock_s, want.sat_clock_s.is_some());
        if let Some(clk) = want.sat_clock_s {
            assert_same_bits(got.sat_clock_s, clk);
        }
        assert_same_bits(got.elevation_deg, want.elevation_deg);
        assert_same_bits(got.azimuth_deg, want.azimuth_deg);
        assert_eq!(got.transmit_offset_us, want.transmit_offset_us);
        assert_same_bits(got.transmit_time_j2000_s, want.transmit_time_j2000_s);
        for axis in 0..3 {
            assert_same_bits(got.los_unit[axis], want.los_unit[axis]);
            assert_same_bits(got.sat_pos_ecef_m[axis], want.sat_pos_ecef_m[axis]);
            assert_same_bits(got.sat_velocity_m_s[axis], want.sat_velocity_m_s[axis]);
        }
    }

    fn assert_media_predicted_bitwise(
        got: &SidereonMediaPredictedObservables,
        want: &MediaPredictedObservables,
    ) {
        assert_predicted_observables_bitwise(&got.prediction, &want.prediction);
        assert_same_bits(got.range_m, want.range_m);
        assert_same_bits(got.media.troposphere_m, want.media.troposphere_m);
        assert_same_bits(got.media.ionosphere_m, want.media.ionosphere_m);
        assert_same_bits(got.media.total_m, want.media.total_m);
    }

    #[test]
    fn sp3_and_ephemeris_source_batch_predictions_match_engine_bitwise() {
        let sp3 = fixture_sp3();
        let sp3_handle = SidereonSp3 { inner: sp3.clone() };
        let interp = SidereonPreciseEphemerisInterpolant {
            inner: PreciseEphemerisInterpolant::from_sp3(&sp3),
        };
        let ionex_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/ionex/synthetic_2map_7x7.20i");
        let ionex_bytes = fs::read(ionex_path).expect("read IONEX fixture");
        let ionex_handle = SidereonIonex {
            inner: Ionex::parse(&ionex_bytes).expect("parse IONEX"),
        };

        let rx1 = [6_378_137.0, 0.0, 0.0];
        let rx2 = [3_977_619.2, 699_426.7, 4_912_524.1];
        let t0 = 646_272_000.0;
        let t1 = 646_272_900.0;
        let core_requests: Vec<PredictRequest> = vec![
            (GnssSatelliteId::new(GnssSystem::Gps, 1).unwrap(), rx1, t0),
            (GnssSatelliteId::new(GnssSystem::Gps, 2).unwrap(), rx1, t0),
            (GnssSatelliteId::new(GnssSystem::Gps, 1).unwrap(), rx2, t1),
            (GnssSatelliteId::new(GnssSystem::Gps, 99).unwrap(), rx1, t0), // unknown sat error row
        ];
        let sat_c: Vec<std::ffi::CString> = ["G01", "G02", "G01", "G99"]
            .iter()
            .map(|s| std::ffi::CString::new(*s).unwrap())
            .collect();
        let c_requests: Vec<SidereonPredictRequest> = core_requests
            .iter()
            .zip(sat_c.iter())
            .map(|(&(_, rx, t), sat)| SidereonPredictRequest {
                sat_id: sat.as_ptr(),
                receiver_ecef_m: rx,
                t_rx_j2000_s: t,
            })
            .collect();

        // 1. SP3 plain batch vs scalar predict + core predict_batch.
        let core_batch = core_predict_batch(&sp3, &core_requests, PredictOptions::default());
        let mut out = vec![zero_predicted_observables(); c_requests.len()];
        let mut out_ok = vec![false; c_requests.len()];
        assert_eq!(
            unsafe {
                sidereon_sp3_observables_batch(
                    &sp3_handle,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    ptr::null(),
                    out.as_mut_ptr(),
                    out_ok.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        for (idx, expected) in core_batch.iter().enumerate() {
            match expected {
                Ok(want) => {
                    assert!(out_ok[idx], "row {idx} expected ok");
                    assert_predicted_observables_bitwise(&out[idx], want);
                    let scalar = observables_predict(
                        &sp3,
                        core_requests[idx].0,
                        core_requests[idx].1,
                        core_requests[idx].2,
                        PredictOptions::default(),
                    )
                    .unwrap();
                    assert_predicted_observables_bitwise(&out[idx], &scalar);
                }
                Err(_) => assert!(!out_ok[idx], "row {idx} expected error"),
            }
        }
        // Row error for G99 is recorded in the observable row-error snapshot.
        let mut row_errors = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_observable_row_errors_snapshot(&mut row_errors) },
            SidereonStatus::Ok
        );
        let mut err_count = 0usize;
        assert_eq!(
            unsafe { sidereon_observable_row_errors_count(row_errors, &mut err_count) },
            SidereonStatus::Ok
        );
        assert_eq!(err_count, 1);
        let mut info = SidereonObservableRowErrorInfo {
            row_index: 0,
            status: SidereonStatus::Ok,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_observable_row_errors_info(row_errors, 0, &mut info) },
            SidereonStatus::Ok
        );
        assert_eq!(info.row_index, 3);
        unsafe { sidereon_observable_row_errors_free(row_errors) };

        // 2. Media-corrected SP3 batch: Niell + Broadcast Klobuchar.
        let mut c_opts = MaybeUninit::<SidereonMediaPredictOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_media_predict_options_v1_init(c_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut c_opts = unsafe { c_opts.assume_init() };
        c_opts.troposphere_enabled = true;
        c_opts.met = SidereonMet {
            pressure_hpa: 1005.5,
            temperature_k: 291.2,
            relative_humidity: 0.65,
        };
        c_opts.tropo_mapping_model = SidereonTropoMappingModel::Niell as u32;
        // Inactive VMF1 fields set to NaN must NOT be validated when Niell is active.
        c_opts.tropo_vmf1_ah = f64::NAN;
        c_opts.tropo_vmf1_aw = f64::NAN;
        c_opts.ionosphere_kind = SidereonObservableIonosphereKind::BroadcastKlobuchar as u32;
        c_opts.klobuchar_alpha = [1.0e-8, 2.0e-8, -5.0e-8, 0.0];
        c_opts.klobuchar_beta = [9.0e4, 0.0, -1.0e5, 0.0];
        // Inactive NeQuick / IONEX fields set to garbage must NOT be validated.
        c_opts.galileo_nequick_ai0 = f64::NAN;
        c_opts.ionex_policy.mapping = 99;

        let mut core_media = MediaPredictOptions::default();
        core_media.media.troposphere = Some(ObservableTroposphereCorrection {
            met: Met::new(1005.5, 291.2, 0.65).unwrap(),
            mapping: MappingModel::Niell,
        });
        core_media.media.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
            sidereon_core::atmosphere::IonoModel::Klobuchar(KlobucharParams {
                alpha: c_opts.klobuchar_alpha,
                beta: c_opts.klobuchar_beta,
            }),
        ));
        let expected_klob = core_predict_batch_with_media(&sp3, &core_requests, core_media);
        let mut media_out = vec![zero_media_predicted_observables(); c_requests.len()];
        let mut media_ok = vec![false; c_requests.len()];
        assert_eq!(
            unsafe {
                sidereon_sp3_observables_batch_with_media(
                    &sp3_handle,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    &c_opts,
                    media_out.as_mut_ptr(),
                    media_ok.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        for (idx, expected) in expected_klob.iter().enumerate() {
            match expected {
                Ok(want) => {
                    assert!(media_ok[idx], "klobuchar row {idx} expected ok");
                    assert_media_predicted_bitwise(&media_out[idx], want);
                }
                Err(_) => assert!(!media_ok[idx], "klobuchar row {idx} expected err"),
            }
        }

        // 3. Media-corrected batch via polymorphic SidereonEphemerisSourceRef (PreciseInterpolant):
        //    VMF1 troposphere + Broadcast Galileo NeQuick-G.
        let mut interp_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
        assert_eq!(
            unsafe {
                sidereon_ephemeris_source_ref_precise_interpolant(&interp, interp_ref.as_mut_ptr())
            },
            SidereonStatus::Ok
        );
        let interp_ref = unsafe { interp_ref.assume_init() };

        c_opts.tropo_mapping_model = SidereonTropoMappingModel::Vmf1 as u32;
        c_opts.tropo_vmf1_ah = 0.001_23;
        c_opts.tropo_vmf1_aw = 0.000_58;
        c_opts.ionosphere_kind = SidereonObservableIonosphereKind::BroadcastGalileoNequickG as u32;
        c_opts.galileo_nequick_ai0 = 85.0;
        c_opts.galileo_nequick_ai1 = 0.12;
        c_opts.galileo_nequick_ai2 = 0.005;

        let mut vmf_nequick = MediaPredictOptions::default();
        vmf_nequick.media.troposphere = Some(ObservableTroposphereCorrection {
            met: Met::new(1005.5, 291.2, 0.65).unwrap(),
            mapping: MappingModel::Vmf1 {
                ah: 0.001_23,
                aw: 0.000_58,
            },
        });
        vmf_nequick.media.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
            sidereon_core::atmosphere::IonoModel::GalileoNequickG(GalileoNequickCoeffs {
                ai0: 85.0,
                ai1: 0.12,
                ai2: 0.005,
            }),
        ));
        let expected_vmf =
            core_predict_batch_with_media(&interp.inner, &core_requests, vmf_nequick);
        assert_eq!(
            unsafe {
                sidereon_ephemeris_source_observables_batch_with_media(
                    &interp_ref,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    &c_opts,
                    media_out.as_mut_ptr(),
                    media_ok.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        for (idx, expected) in expected_vmf.iter().enumerate() {
            match expected {
                Ok(want) => {
                    assert!(media_ok[idx], "vmf/nequick row {idx} expected ok");
                    assert_media_predicted_bitwise(&media_out[idx], want);
                }
                Err(_) => assert!(!media_ok[idx]),
            }
        }

        // 4. Polymorphic SidereonEphemerisSourceRef plain batch (SP3).
        let mut sp3_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
        assert_eq!(
            unsafe { sidereon_ephemeris_source_ref_sp3(&sp3_handle, sp3_ref.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let sp3_ref = unsafe { sp3_ref.assume_init() };
        assert_eq!(
            unsafe {
                sidereon_ephemeris_source_observables_batch(
                    &sp3_ref,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    ptr::null(),
                    out.as_mut_ptr(),
                    out_ok.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        for (idx, expected) in core_batch.iter().enumerate() {
            if let Ok(want) = expected {
                assert!(out_ok[idx]);
                assert_predicted_observables_bitwise(&out[idx], want);
            }
        }

        // 5. IONEX with policy via SP3 media batch.
        c_opts.troposphere_enabled = false;
        // Inactive met set to invalid negative values must NOT be checked when disabled.
        c_opts.met.pressure_hpa = -1.0;
        c_opts.tropo_mapping_model = 77;
        c_opts.ionosphere_kind = SidereonObservableIonosphereKind::IonexWithPolicy as u32;
        c_opts.ionex = &ionex_handle;
        c_opts.ionex_policy = sidereon_ionex_slant_policy_init(
            SidereonIonexCoveragePolicy::Hold as u32,
            SidereonIonexMissingNodePolicy::Renormalize as u32,
            SidereonIonexMappingPolicy::SingleLayer as u32,
        );
        let core_policy = IonexSlantPolicy::default()
            .with_coverage(IonexCoveragePolicy::Hold)
            .with_missing_nodes(IonexMissingNodePolicy::Renormalize)
            .with_mapping(IonexMappingPolicy::SingleLayer);
        let mut core_ionex = MediaPredictOptions::default();
        core_ionex.media.ionosphere = Some(ObservableIonosphereCorrection::IonexWithPolicy(
            &ionex_handle.inner,
            core_policy,
        ));
        let expected_ionex = core_predict_batch_with_media(&sp3, &core_requests, core_ionex);
        assert_eq!(
            unsafe {
                sidereon_sp3_observables_batch_with_media(
                    &sp3_handle,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    &c_opts,
                    media_out.as_mut_ptr(),
                    media_ok.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        for (idx, expected) in expected_ionex.iter().enumerate() {
            match expected {
                Ok(want) => {
                    assert!(media_ok[idx], "ionex row {idx} expected ok");
                    assert_media_predicted_bitwise(&media_out[idx], want);
                }
                Err(_) => assert!(!media_ok[idx]),
            }
        }

        // 6. Empty batch with NULL arrays succeeds.
        assert_eq!(
            unsafe {
                sidereon_sp3_observables_batch_with_media(
                    &sp3_handle,
                    ptr::null(),
                    0,
                    ptr::null(),
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            },
            SidereonStatus::Ok
        );

        // 7. Error paths clear stale row/engine errors (unknown ionosphere_kind, bad ABI, null ionex).
        let mut bad_opts = c_opts;
        bad_opts.abi_version = 99;
        assert_eq!(
            unsafe {
                sidereon_sp3_observables_batch_with_media(
                    &sp3_handle,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    &bad_opts,
                    media_out.as_mut_ptr(),
                    media_ok.as_mut_ptr(),
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert!(crate::engine_error::snapshot_engine_error_for_test().is_none());

        bad_opts = c_opts;
        bad_opts.ionosphere_kind = 42;
        assert_eq!(
            unsafe {
                sidereon_sp3_observables_batch_with_media(
                    &sp3_handle,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    &bad_opts,
                    media_out.as_mut_ptr(),
                    media_ok.as_mut_ptr(),
                )
            },
            SidereonStatus::InvalidArgument
        );

        bad_opts = c_opts;
        bad_opts.ionex = ptr::null();
        assert_eq!(
            unsafe {
                sidereon_sp3_observables_batch_with_media(
                    &sp3_handle,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    &bad_opts,
                    media_out.as_mut_ptr(),
                    media_ok.as_mut_ptr(),
                )
            },
            SidereonStatus::NullPointer
        );
    }

    #[test]
    fn broadcast_batch_with_media_matches_engine_bitwise() {
        let nav_bytes = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut broadcast_handle = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut broadcast_handle,
                )
            },
            SidereonStatus::Ok
        );
        let broadcast_ref = unsafe { &*broadcast_handle };

        let rx = [3_582_105.0, 532_590.0, 5_232_754.0];
        let t = 646_358_400.0;
        let core_requests: Vec<PredictRequest> = vec![
            (GnssSatelliteId::new(GnssSystem::Gps, 1).unwrap(), rx, t),
            (GnssSatelliteId::new(GnssSystem::Gps, 3).unwrap(), rx, t),
            (GnssSatelliteId::new(GnssSystem::Gps, 99).unwrap(), rx, t),
        ];
        let sat_c: Vec<std::ffi::CString> = ["G01", "G03", "G99"]
            .iter()
            .map(|s| std::ffi::CString::new(*s).unwrap())
            .collect();
        let c_requests: Vec<SidereonPredictRequest> = core_requests
            .iter()
            .zip(sat_c.iter())
            .map(|(&(_, rx, t), sat)| SidereonPredictRequest {
                sat_id: sat.as_ptr(),
                receiver_ecef_m: rx,
                t_rx_j2000_s: t,
            })
            .collect();

        let mut c_opts = MaybeUninit::<SidereonMediaPredictOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_media_predict_options_v1_init(c_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut c_opts = unsafe { c_opts.assume_init() };
        c_opts.troposphere_enabled = true;
        c_opts.ionosphere_kind = SidereonObservableIonosphereKind::BroadcastKlobuchar as u32;

        let mut core_opts = MediaPredictOptions::default();
        core_opts.media.troposphere = Some(ObservableTroposphereCorrection::default());
        core_opts.media.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
            sidereon_core::atmosphere::IonoModel::Klobuchar(KlobucharParams {
                alpha: [0.0; 4],
                beta: [0.0; 4],
            }),
        ));
        let expected =
            core_predict_batch_with_media(broadcast_ref.inner.as_ref(), &core_requests, core_opts);

        let mut out = vec![zero_media_predicted_observables(); c_requests.len()];
        let mut ok = vec![false; c_requests.len()];
        assert_eq!(
            unsafe {
                sidereon_broadcast_observables_batch_with_media(
                    broadcast_handle,
                    c_requests.as_ptr(),
                    c_requests.len(),
                    &c_opts,
                    out.as_mut_ptr(),
                    ok.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        for (idx, exp) in expected.iter().enumerate() {
            match exp {
                Ok(want) => {
                    assert!(ok[idx], "broadcast row {idx} expected ok");
                    assert_media_predicted_bitwise(&out[idx], want);
                }
                Err(_) => assert!(!ok[idx], "broadcast row {idx} expected err"),
            }
        }
        unsafe { sidereon_broadcast_ephemeris_free(broadcast_handle) };
    }

    #[test]
    fn emission_media_batch_v2_vmf1_broadcast_iono_and_custom_met_match_engine_bitwise() {
        let sp3_bytes =
            include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
        let sp3 = Sp3::parse(sp3_bytes)
            .unwrap()
            .with_interpolation_options(Sp3InterpolationOptions::default());
        let sp3_handle = SidereonSp3 { inner: sp3 };

        let ionex_bytes = include_bytes!("../tests/fixtures/ionex/synthetic_2map_7x7.20i");
        let ionex = Ionex::parse(ionex_bytes).unwrap();
        let ionex_handle = SidereonIonex { inner: ionex };

        let nav_bytes = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut broadcast_handle = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut broadcast_handle,
                )
            },
            SidereonStatus::Ok
        );
        let broadcast_ref = unsafe { &*broadcast_handle };

        // Receiver at lat = 40 deg, lon = 10 deg, h = 2000 m (non-zero altitude
        // so local Met(795 hPa, 275 K, 0.20 RH) differs substantially from standard Met).
        let receiver_geo =
            Wgs84Geodetic::new(40.0_f64.to_radians(), 10.0_f64.to_radians(), 2000.0).unwrap();
        let receiver_ecef = geodetic_to_itrf(receiver_geo).unwrap().as_array();
        let t_sp3 = 646_272_000.0 + 3600.0;
        let visible_sats: Vec<GnssSatelliteId> = (1..=32)
            .filter_map(|prn| {
                let sat = GnssSatelliteId::new(GnssSystem::Gps, prn).unwrap();
                let pred = observables_predict(
                    &sp3_handle.inner,
                    sat,
                    receiver_ecef,
                    t_sp3,
                    PredictOptions::default(),
                )
                .ok()?;
                (pred.elevation_deg > 15.0).then_some(sat)
            })
            .take(2)
            .collect();
        assert_eq!(visible_sats.len(), 2);
        let core_sats = [
            visible_sats[0],
            visible_sats[1],
            GnssSatelliteId::new(GnssSystem::Gps, 99).unwrap(),
        ];
        let sat_c: Vec<std::ffi::CString> = core_sats
            .iter()
            .map(|s| std::ffi::CString::new(s.to_string()).unwrap())
            .collect();
        let sat_ptrs: Vec<*const c_char> = sat_c.iter().map(|s| s.as_ptr()).collect();
        let epochs_sp3 = [t_sp3; 3];

        let run_sp3_v2_and_check =
            |c_opts: &SidereonEmissionMediaOptionsV2, core_opts: EmissionMediaBatchOptions<'_>| {
                let expected = observables_emission_media_batch_at_j2000_s(
                    &sp3_handle.inner,
                    &core_sats,
                    &epochs_sp3,
                    receiver_ecef,
                    core_opts,
                )
                .unwrap();
                let n = core_sats.len();
                let mut pos = vec![0.0_f64; n * 3];
                let mut has_pos = vec![false; n];
                let mut clk = vec![0.0_f64; n];
                let mut has_clk = vec![false; n];
                let mut iono = vec![0.0_f64; n];
                let mut has_iono = vec![false; n];
                let mut tropo = vec![0.0_f64; n];
                let mut has_tropo = vec![false; n];
                let mut statuses = vec![SidereonEmissionMediaStatus::Error; n];
                let mut result_statuses = vec![SidereonStatus::Panic; n];
                assert_eq!(
                    unsafe {
                        sidereon_sp3_emission_media_batch_at_j2000_s_v2(
                            &sp3_handle,
                            sat_ptrs.as_ptr(),
                            epochs_sp3.as_ptr(),
                            n,
                            receiver_ecef.as_ptr(),
                            c_opts,
                            pos.as_mut_ptr(),
                            has_pos.as_mut_ptr(),
                            clk.as_mut_ptr(),
                            has_clk.as_mut_ptr(),
                            iono.as_mut_ptr(),
                            has_iono.as_mut_ptr(),
                            tropo.as_mut_ptr(),
                            has_tropo.as_mut_ptr(),
                            statuses.as_mut_ptr(),
                            result_statuses.as_mut_ptr(),
                        )
                    },
                    SidereonStatus::Ok
                );
                let mut any_valid = false;
                for i in 0..n {
                    assert_eq!(has_pos[i], expected.positions_ecef_m[i].is_some());
                    if let Some(p) = expected.positions_ecef_m[i] {
                        for k in 0..3 {
                            assert_eq!(pos[i * 3 + k].to_bits(), p[k].to_bits());
                        }
                    }
                    assert_eq!(has_clk[i], expected.clocks_s[i].is_some());
                    if let Some(c) = expected.clocks_s[i] {
                        assert_eq!(clk[i].to_bits(), c.to_bits());
                    }
                    assert_eq!(has_iono[i], expected.ionosphere_slant_delays_m[i].is_some());
                    if let Some(d) = expected.ionosphere_slant_delays_m[i] {
                        assert_eq!(iono[i].to_bits(), d.to_bits());
                    }
                    assert_eq!(has_tropo[i], expected.troposphere_delays_m[i].is_some());
                    if let Some(d) = expected.troposphere_delays_m[i] {
                        assert_eq!(tropo[i].to_bits(), d.to_bits());
                    }
                    if statuses[i] == SidereonEmissionMediaStatus::Valid {
                        any_valid = true;
                    }
                }
                assert!(any_valid);
                (tropo, iono, statuses)
            };

        let mut base_opts = MaybeUninit::<SidereonEmissionMediaOptionsV2>::uninit();
        assert_eq!(
            unsafe { sidereon_emission_media_options_v2_init(base_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let base_opts = unsafe { base_opts.assume_init() };

        // 1. VMF1 + Broadcast Klobuchar + local surface Met (795 hPa, 275 K, 0.20 RH).
        let mut vmf1_klob = base_opts;
        vmf1_klob.troposphere_enabled = true;
        vmf1_klob.met = SidereonMet {
            pressure_hpa: 795.0,
            temperature_k: 275.0,
            relative_humidity: 0.20,
        };
        vmf1_klob.tropo_mapping_model = SidereonTropoMappingModel::Vmf1 as u32;
        vmf1_klob.tropo_vmf1_ah = 0.001_232_03;
        vmf1_klob.tropo_vmf1_aw = 0.000_556_5;
        vmf1_klob.ionosphere_kind = SidereonObservableIonosphereKind::BroadcastKlobuchar as u32;
        vmf1_klob.klobuchar_alpha = [1.0e-8, 1.5e-8, -5.96e-8, -5.96e-8];
        vmf1_klob.klobuchar_beta = [9.0e4, 1.31e5, -1.96e5, -1.96e5];
        // Inactive NeQuick / IONEX fields left garbage to verify they are not checked.
        vmf1_klob.galileo_nequick_ai0 = f64::NAN;
        vmf1_klob.ionex = ptr::null();

        let mut core_vmf1_klob = EmissionMediaBatchOptions::default();
        core_vmf1_klob.media.troposphere = Some(ObservableTroposphereCorrection {
            met: Met::new(795.0, 275.0, 0.20).unwrap(),
            mapping: MappingModel::Vmf1 {
                ah: 0.001_232_03,
                aw: 0.000_556_5,
            },
        });
        core_vmf1_klob.media.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
            sidereon_core::atmosphere::IonoModel::Klobuchar(KlobucharParams {
                alpha: vmf1_klob.klobuchar_alpha,
                beta: vmf1_klob.klobuchar_beta,
            }),
        ));
        let (tropo_local, iono_klob, _) = run_sp3_v2_and_check(&vmf1_klob, core_vmf1_klob);

        // Compare against default Niell + standard Met: delays must differ.
        let mut niell_std = base_opts;
        niell_std.troposphere_enabled = true;
        niell_std.tropo_vmf1_ah = f64::NAN; // inactive under Niell
        let mut core_niell_std = EmissionMediaBatchOptions::default();
        core_niell_std.media.troposphere = Some(ObservableTroposphereCorrection::default());
        let (tropo_std, _, statuses_std) = run_sp3_v2_and_check(&niell_std, core_niell_std);
        for i in 0..core_sats.len() {
            if statuses_std[i] == SidereonEmissionMediaStatus::Valid {
                assert_ne!(tropo_local[i].to_bits(), tropo_std[i].to_bits());
                assert!(iono_klob[i] > 0.0);
            }
        }

        // 2. VMF1 + Broadcast Galileo NeQuick-G.
        let mut vmf1_nequick = vmf1_klob;
        vmf1_nequick.ionosphere_kind =
            SidereonObservableIonosphereKind::BroadcastGalileoNequickG as u32;
        vmf1_nequick.galileo_nequick_ai0 = 63.7;
        vmf1_nequick.galileo_nequick_ai1 = 0.0;
        vmf1_nequick.galileo_nequick_ai2 = 0.0;
        vmf1_nequick.klobuchar_alpha = [f64::NAN; 4]; // inactive under NeQuick-G
        let mut core_nequick = core_vmf1_klob;
        core_nequick.media.ionosphere = Some(ObservableIonosphereCorrection::Broadcast(
            sidereon_core::atmosphere::IonoModel::GalileoNequickG(GalileoNequickCoeffs {
                ai0: 63.7,
                ai1: 0.0,
                ai2: 0.0,
            }),
        ));
        run_sp3_v2_and_check(&vmf1_nequick, core_nequick);

        // 3. IonexWithPolicy (Hold).
        let mut ionex_hold = base_opts;
        ionex_hold.troposphere_enabled = true;
        ionex_hold.ionosphere_kind = SidereonObservableIonosphereKind::IonexWithPolicy as u32;
        ionex_hold.ionex = &ionex_handle;
        ionex_hold.ionex_policy = SidereonIonexSlantPolicy {
            coverage: SidereonIonexCoveragePolicy::Hold as u32,
            missing_nodes: SidereonIonexMissingNodePolicy::Strict as u32,
            mapping: SidereonIonexMappingPolicy::SingleLayer as u32,
        };
        let mut core_ionex_hold = EmissionMediaBatchOptions::default();
        core_ionex_hold.media.troposphere = Some(ObservableTroposphereCorrection::default());
        let mut hold_policy = IonexSlantPolicy::default();
        hold_policy.coverage = IonexCoveragePolicy::Hold;
        core_ionex_hold.media.ionosphere = Some(ObservableIonosphereCorrection::IonexWithPolicy(
            &ionex_handle.inner,
            hold_policy,
        ));
        run_sp3_v2_and_check(&ionex_hold, core_ionex_hold);

        // 4. Broadcast V2 with VMF1 + Klobuchar matches engine bit-for-bit.
        let t_bc = 646_358_400.0;
        let epochs_bc = [t_bc; 3];
        let expected_bc = observables_emission_media_batch_at_j2000_s(
            broadcast_ref.inner.as_ref(),
            &core_sats,
            &epochs_bc,
            receiver_ecef,
            core_vmf1_klob,
        )
        .unwrap();
        let n = core_sats.len();
        let mut pos = vec![0.0_f64; n * 3];
        let mut has_pos = vec![false; n];
        let mut clk = vec![0.0_f64; n];
        let mut has_clk = vec![false; n];
        let mut iono = vec![0.0_f64; n];
        let mut has_iono = vec![false; n];
        let mut tropo = vec![0.0_f64; n];
        let mut has_tropo = vec![false; n];
        let mut statuses = vec![SidereonEmissionMediaStatus::Error; n];
        let mut result_statuses = vec![SidereonStatus::Panic; n];
        assert_eq!(
            unsafe {
                sidereon_broadcast_emission_media_batch_at_j2000_s_v2(
                    broadcast_handle,
                    sat_ptrs.as_ptr(),
                    epochs_bc.as_ptr(),
                    n,
                    receiver_ecef.as_ptr(),
                    &vmf1_klob,
                    pos.as_mut_ptr(),
                    has_pos.as_mut_ptr(),
                    clk.as_mut_ptr(),
                    has_clk.as_mut_ptr(),
                    iono.as_mut_ptr(),
                    has_iono.as_mut_ptr(),
                    tropo.as_mut_ptr(),
                    has_tropo.as_mut_ptr(),
                    statuses.as_mut_ptr(),
                    result_statuses.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        for i in 0..n {
            assert_eq!(
                has_iono[i],
                expected_bc.ionosphere_slant_delays_m[i].is_some()
            );
            if let Some(d) = expected_bc.ionosphere_slant_delays_m[i] {
                assert_eq!(iono[i].to_bits(), d.to_bits());
            }
            assert_eq!(has_tropo[i], expected_bc.troposphere_delays_m[i].is_some());
            if let Some(d) = expected_bc.troposphere_delays_m[i] {
                assert_eq!(tropo[i].to_bits(), d.to_bits());
            }
        }

        // 5. Validation errors: bad ABI version, bad mapping/iono enum, null ionex, bad met.
        let mut check_bad = |bad_opts: &SidereonEmissionMediaOptionsV2,
                             expected_status: SidereonStatus| {
            assert_eq!(
                unsafe {
                    sidereon_sp3_emission_media_batch_at_j2000_s_v2(
                        &sp3_handle,
                        sat_ptrs.as_ptr(),
                        epochs_sp3.as_ptr(),
                        n,
                        receiver_ecef.as_ptr(),
                        bad_opts,
                        pos.as_mut_ptr(),
                        has_pos.as_mut_ptr(),
                        clk.as_mut_ptr(),
                        has_clk.as_mut_ptr(),
                        iono.as_mut_ptr(),
                        has_iono.as_mut_ptr(),
                        tropo.as_mut_ptr(),
                        has_tropo.as_mut_ptr(),
                        statuses.as_mut_ptr(),
                        result_statuses.as_mut_ptr(),
                    )
                },
                expected_status
            );
        };
        let mut bad = base_opts;
        bad.abi_version = 99;
        check_bad(&bad, SidereonStatus::InvalidArgument);
        bad = base_opts;
        bad.troposphere_enabled = true;
        bad.tropo_mapping_model = 99;
        check_bad(&bad, SidereonStatus::InvalidArgument);
        bad = base_opts;
        bad.ionosphere_kind = 99;
        check_bad(&bad, SidereonStatus::InvalidArgument);
        bad = base_opts;
        bad.ionosphere_kind = SidereonObservableIonosphereKind::Ionex as u32;
        bad.ionex = ptr::null();
        check_bad(&bad, SidereonStatus::NullPointer);
        bad = base_opts;
        bad.troposphere_enabled = true;
        bad.met.pressure_hpa = -5.0;
        check_bad(&bad, SidereonStatus::InvalidArgument);

        unsafe { sidereon_broadcast_ephemeris_free(broadcast_handle) };
    }
}
