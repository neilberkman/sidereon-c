use super::*;

fn tropo_core_error(fn_name: &str, error: sidereon_core::Error) -> SidereonStatus {
    crate::engine_error::record_engine_error(
        crate::engine_error::SidereonEngineErrorFamily::Atmosphere,
        fn_name,
        crate::engine_error::core_error_value(&error),
    );
    extra_invalid_arg(fn_name, error)
}

fn tropo_frame_error(
    fn_name: &str,
    field: &str,
    error: sidereon_core::FrameValueError,
) -> SidereonStatus {
    let message = error.to_string();
    match error {
        sidereon_core::FrameValueError::InvalidInput {
            field: input_field,
            reason,
        } => {
            crate::engine_error::record_engine_error(
                crate::engine_error::SidereonEngineErrorFamily::Atmosphere,
                fn_name,
                serde_json::json!({
                    "kind": "frame_value_invalid_input",
                    "message": message.clone(),
                    "field": input_field,
                    "reason": reason,
                }),
            );
            set_last_error(format!("{fn_name}: {field}: {message}"));
            SidereonStatus::InvalidArgument
        }
    }
}

fn tropo_time_error(
    fn_name: &str,
    error: sidereon_core::astro::time::model::TimeModelError,
) -> SidereonStatus {
    let message = error.to_string();
    match error {
        sidereon_core::astro::time::model::TimeModelError::InvalidInput { field, reason } => {
            crate::engine_error::record_engine_error(
                crate::engine_error::SidereonEngineErrorFamily::Atmosphere,
                fn_name,
                serde_json::json!({
                    "kind": "time_model_invalid_input",
                    "message": message.clone(),
                    "field": field,
                    "reason": reason,
                }),
            );
            set_last_error(format!("{fn_name}: {message}"));
            SidereonStatus::InvalidArgument
        }
    }
}

fn tropo_receiver(
    fn_name: &str,
    field: &str,
    receiver: SidereonGeodetic,
) -> Result<Wgs84Geodetic, SidereonStatus> {
    Wgs84Geodetic::new(receiver.lat_rad, receiver.lon_rad, receiver.height_m)
        .map_err(|error| tropo_frame_error(fn_name, field, error))
}

// --- Troposphere (sidereon_core::atmosphere::troposphere) --------------------

/// Surface meteorology, mirroring sidereon_core::atmosphere::troposphere::Met.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMet {
    /// Pressure in hectopascals (millibars).
    pub pressure_hpa: f64,
    /// Temperature in kelvin.
    pub temperature_k: f64,
    /// Relative humidity as a unit fraction in [0, 1].
    pub relative_humidity: f64,
}

/// The engine's standard atmosphere at sea level.
pub(crate) fn sea_level_met() -> SidereonMet {
    let met = Met::STANDARD_SEA_LEVEL;
    SidereonMet {
        pressure_hpa: met.pressure_hpa,
        temperature_k: met.temperature_k,
        relative_humidity: met.relative_humidity,
    }
}

/// Initialize a SidereonMet with the standard atmosphere at sea level: 1013.25 hPa,
/// 288.15 K, 0.5 relative humidity. The functions that take a SidereonMet use it as
/// the weather at the station, whatever its height, and refuse zeros.
///
/// Safety: out_met must point to a SidereonMet.
#[no_mangle]
pub unsafe extern "C" fn sidereon_met_init(out_met: *mut SidereonMet) -> SidereonStatus {
    ffi_boundary("sidereon_met_init", SidereonStatus::Panic, || {
        let out_met = c_try!(require_out(out_met, "sidereon_met_init", "out_met"));
        *out_met = sea_level_met();
        SidereonStatus::Ok
    })
}

/// Zenith troposphere delay split, mirroring
/// sidereon_core::atmosphere::troposphere::ZenithDelay.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonZenithDelay {
    /// Hydrostatic (dry) zenith delay, meters.
    pub dry_m: f64,
    /// Wet zenith delay, meters.
    pub wet_m: f64,
}

/// Troposphere mapping factors, mirroring
/// sidereon_core::atmosphere::troposphere::MappingFactors.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonMappingFactors {
    /// Hydrostatic (dry) mapping factor.
    pub dry: f64,
    /// Wet mapping factor.
    pub wet: f64,
}

/// Troposphere mapping error category.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTropoMappingErrorKind {
    /// No mapping error.
    None = 0,
    /// Elevation is below the Niell mapping validity bound.
    LowElevation = 1,
    /// Another invalid input was rejected by core.
    InvalidInput = 2,
}

/// Typed troposphere mapping error detail.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTropoMappingError {
    /// Error kind as SidereonTropoMappingErrorKind.
    pub kind: u32,
    /// Input elevation, radians.
    pub elevation_rad: f64,
    /// Minimum supported mapping elevation, radians.
    pub min_elevation_rad: f64,
}

/// Zenith troposphere delay model selector for versioned zenith options.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTropoZenithModel {
    /// Saastamoinen (1972) hydrostatic and wet zenith delays.
    Saastamoinen = 0,
    /// Saastamoinen hydrostatic term plus an altitude-scaled exponential ZWD wet profile.
    ZwdAltitudeScaled = 1,
}

/// Closed altitude interval in meters applied before evaluating a ZWD profile,
/// mirroring `sidereon_core::atmosphere::troposphere::AltitudeClamp`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonZwdAltitudeClamp {
    /// Lower endpoint in meters (`min_m <= max_m`).
    pub min_m: f64,
    /// Upper endpoint in meters (`max_m >= min_m`).
    pub max_m: f64,
}

/// Exponential zenith wet-delay profile, mirroring
/// `sidereon_core::atmosphere::troposphere::ZwdProfile`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonZwdProfile {
    /// Closed altitude interval applied before evaluating the wet profile.
    pub altitude_clamp: SidereonZwdAltitudeClamp,
    /// Sea-level zenith wet delay in meters (finite, non-negative).
    pub sea_level_zenith_wet_delay_m: f64,
    /// Exponential wet-delay scale height in meters (finite, positive).
    pub wet_scale_height_m: f64,
}

/// ABI version for `SidereonTropoZenithOptionsV1`.
pub const SIDEREON_TROPO_ZENITH_OPTIONS_V1_ABI: u32 = 1;

/// Versioned troposphere zenith-delay options. Initialize with
/// `sidereon_tropo_zenith_options_v1_init`. `zwd_profile` is read only when
/// `model == SIDEREON_TROPO_ZENITH_MODEL_ZWD_ALTITUDE_SCALED`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonTropoZenithOptionsV1 {
    /// ABI version; must be `SIDEREON_TROPO_ZENITH_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// Zenith model selector (`SidereonTropoZenithModel`).
    pub model: u32,
    /// Exponential wet-delay profile (read only when `model == ZwdAltitudeScaled`).
    pub zwd_profile: SidereonZwdProfile,
}

/// Epoch metadata for the XYZ ZWD slant-delay helper, mirroring
/// `sidereon_core::atmosphere::troposphere::ZwdEpoch`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonZwdEpoch {
    /// Unix timestamp in nanoseconds retained with the epoch.
    pub unix_nanos: i64,
    /// Day of year in `1..=366` driving the Niell seasonal term.
    pub day_of_year: u16,
}

/// ABI version for `SidereonZwdSlantOptionsV1`.
pub const SIDEREON_ZWD_SLANT_OPTIONS_V1_ABI: u32 = 1;

/// Versioned options for `sidereon_tropo_zwd_delay_xyz`, mirroring
/// `sidereon_core::atmosphere::troposphere::ZwdSlantOptions`. Initialize with
/// `sidereon_zwd_slant_options_v1_init`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonZwdSlantOptionsV1 {
    /// ABI version; must be `SIDEREON_ZWD_SLANT_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// Epoch metadata (`day_of_year` must be in `1..=366`).
    pub epoch: SidereonZwdEpoch,
    /// Altitude-scaled exponential wet-delay profile.
    pub profile: SidereonZwdProfile,
}

fn default_zwd_profile_c() -> SidereonZwdProfile {
    let p = sidereon_core::atmosphere::troposphere::ZwdProfile::default();
    SidereonZwdProfile {
        altitude_clamp: SidereonZwdAltitudeClamp {
            min_m: p.altitude_clamp.min_m,
            max_m: p.altitude_clamp.max_m,
        },
        sea_level_zenith_wet_delay_m: p.sea_level_zenith_wet_delay_m,
        wet_scale_height_m: p.wet_scale_height_m,
    }
}

fn zwd_profile_from_c(p: SidereonZwdProfile) -> sidereon_core::atmosphere::troposphere::ZwdProfile {
    sidereon_core::atmosphere::troposphere::ZwdProfile {
        altitude_clamp: sidereon_core::atmosphere::troposphere::AltitudeClamp {
            min_m: p.altitude_clamp.min_m,
            max_m: p.altitude_clamp.max_m,
        },
        sea_level_zenith_wet_delay_m: p.sea_level_zenith_wet_delay_m,
        wet_scale_height_m: p.wet_scale_height_m,
    }
}

/// Initialize a `SidereonZwdProfile` with engine defaults
/// (`ZwdProfile::default()`).
///
/// Safety: `out_profile` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_zwd_profile_init(
    out_profile: *mut SidereonZwdProfile,
) -> SidereonStatus {
    const OP: &str = "sidereon_zwd_profile_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_profile = c_try!(require_out(out_profile, OP, "out_profile"));
        *out_profile = default_zwd_profile_c();
        SidereonStatus::Ok
    })
}

/// Initialize versioned troposphere zenith options with engine defaults
/// (`TropoModel::Saastamoinen` and `ZwdProfile::default()`).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_zenith_options_v1_init(
    out_options: *mut SidereonTropoZenithOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_zenith_options_v1_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        *out_options = SidereonTropoZenithOptionsV1 {
            abi_version: SIDEREON_TROPO_ZENITH_OPTIONS_V1_ABI,
            model: SidereonTropoZenithModel::Saastamoinen as u32,
            zwd_profile: default_zwd_profile_c(),
        };
        SidereonStatus::Ok
    })
}

/// Initialize versioned XYZ ZWD slant-delay options with engine defaults
/// (`unix_nanos = 0`, `day_of_year = 1`, `ZwdProfile::default()`).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_zwd_slant_options_v1_init(
    out_options: *mut SidereonZwdSlantOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_zwd_slant_options_v1_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        *out_options = SidereonZwdSlantOptionsV1 {
            abi_version: SIDEREON_ZWD_SLANT_OPTIONS_V1_ABI,
            epoch: SidereonZwdEpoch {
                unix_nanos: 0,
                day_of_year: 1,
            },
            profile: default_zwd_profile_c(),
        };
        SidereonStatus::Ok
    })
}

/// Zenith hydrostatic and wet troposphere delay selecting either Saastamoinen
/// or `TropoModel::ZwdAltitudeScaled(ZwdProfile)`. `options` may be NULL for
/// `TropoModel::Saastamoinen`. Delegates to
/// `sidereon_core::atmosphere::troposphere::tropo_zenith`.
///
/// Safety: `met` must point to a `SidereonMet`; `options` must be NULL or
/// point to a `SidereonTropoZenithOptionsV1`; `out` must point to writable
/// storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_zenith_delay_with_options(
    receiver: SidereonGeodetic,
    met: *const SidereonMet,
    options: *const SidereonTropoZenithOptionsV1,
    out: *mut SidereonZenithDelay,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_zenith_delay_with_options";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonZenithDelay {
            dry_m: 0.0,
            wet_m: 0.0,
        };
        let model = match options.as_ref() {
            None => sidereon_core::atmosphere::troposphere::TropoModel::Saastamoinen,
            Some(opts) => {
                if opts.abi_version != SIDEREON_TROPO_ZENITH_OPTIONS_V1_ABI {
                    set_last_error(format!(
                        "{OP}: unsupported SidereonTropoZenithOptionsV1 abi_version {}",
                        opts.abi_version
                    ));
                    return SidereonStatus::InvalidArgument;
                }
                match opts.model {
                    v if v == SidereonTropoZenithModel::Saastamoinen as u32 => {
                        sidereon_core::atmosphere::troposphere::TropoModel::Saastamoinen
                    }
                    v if v == SidereonTropoZenithModel::ZwdAltitudeScaled as u32 => {
                        sidereon_core::atmosphere::troposphere::TropoModel::ZwdAltitudeScaled(
                            zwd_profile_from_c(opts.zwd_profile),
                        )
                    }
                    other => {
                        set_last_error(format!("{OP}: unknown tropo zenith model {other}"));
                        return SidereonStatus::InvalidArgument;
                    }
                }
            }
        };
        let receiver = c_try!(tropo_receiver(OP, "receiver", receiver));
        let met = c_try!(require_ref(met, OP, "met"));
        let met = c_try!(met_from_c(OP, met));
        match sidereon_core::atmosphere::troposphere::tropo_zenith(model, receiver, met) {
            Ok(z) => {
                *out = SidereonZenithDelay {
                    dry_m: z.dry_m,
                    wet_m: z.wet_m,
                };
                SidereonStatus::Ok
            }
            Err(err) => tropo_core_error(OP, err),
        }
    })
}

/// Evaluate the altitude-scaled exponential zenith wet delay in meters at
/// `height_m`. `profile` may be NULL for `ZwdProfile::default()`. Delegates to
/// `sidereon_core::atmosphere::troposphere::zwd_zenith_wet_delay`.
///
/// Safety: `profile` must be NULL or point to a `SidereonZwdProfile`;
/// `out_delay_m` must point to a writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_zwd_zenith_wet_delay(
    profile: *const SidereonZwdProfile,
    height_m: f64,
    out_delay_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_zwd_zenith_wet_delay";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_delay_m = c_try!(require_out(out_delay_m, OP, "out_delay_m"));
        *out_delay_m = 0.0;
        let profile = match profile.as_ref() {
            None => sidereon_core::atmosphere::troposphere::ZwdProfile::default(),
            Some(p) => zwd_profile_from_c(*p),
        };
        match sidereon_core::atmosphere::troposphere::zwd_zenith_wet_delay(profile, height_m) {
            Ok(delay) => {
                *out_delay_m = delay;
                SidereonStatus::Ok
            }
            Err(err) => tropo_core_error(OP, err),
        }
    })
}

/// Evaluate the total altitude-scaled ZWD slant delay in meters from satellite
/// and receiver ECEF positions (`tropo_zwd_delay_xyz`).
///
/// When `receiver_lon_lat_alt_deg_m` is non-NULL it supplies `[lon_deg, lat_deg,
/// ellipsoidal_height_m]` directly to the core helper; when NULL, `receiver_xyz_m`
/// is converted using the engine's WGS84 `itrf_to_geodetic`.
///
/// Safety: `options` must point to a `SidereonZwdSlantOptionsV1`; `sat_xyz_m`
/// and `receiver_xyz_m` must each point to 3 readable doubles;
/// `receiver_lon_lat_alt_deg_m` must be NULL or point to 3 readable doubles;
/// `out_delay_m` must point to a writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_zwd_delay_xyz(
    options: *const SidereonZwdSlantOptionsV1,
    sat_xyz_m: *const f64,
    receiver_xyz_m: *const f64,
    receiver_lon_lat_alt_deg_m: *const f64,
    out_delay_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_zwd_delay_xyz";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_delay_m = c_try!(require_out(out_delay_m, OP, "out_delay_m"));
        *out_delay_m = 0.0;
        let opts = c_try!(require_ref(options, OP, "options"));
        if opts.abi_version != SIDEREON_ZWD_SLANT_OPTIONS_V1_ABI {
            set_last_error(format!(
                "{OP}: unsupported SidereonZwdSlantOptionsV1 abi_version {}",
                opts.abi_version
            ));
            return SidereonStatus::InvalidArgument;
        }
        let sat_xyz = c_try!(read_vec3(OP, "sat_xyz_m", sat_xyz_m));
        let receiver_xyz = c_try!(read_vec3(OP, "receiver_xyz_m", receiver_xyz_m));
        let explicit_lla = if receiver_lon_lat_alt_deg_m.is_null() {
            None
        } else {
            Some(c_try!(read_vec3(
                OP,
                "receiver_lon_lat_alt_deg_m",
                receiver_lon_lat_alt_deg_m
            )))
        };
        let core_epoch = match sidereon_core::atmosphere::troposphere::ZwdEpoch::new(
            opts.epoch.unix_nanos,
            opts.epoch.day_of_year,
        ) {
            Ok(epoch) => epoch,
            Err(err) => return tropo_core_error(OP, err),
        };
        let core_options = match sidereon_core::atmosphere::troposphere::ZwdSlantOptions::new(
            core_epoch,
            zwd_profile_from_c(opts.profile),
        ) {
            Ok(o) => o,
            Err(err) => return tropo_core_error(OP, err),
        };
        let result = sidereon_core::atmosphere::troposphere::tropo_zwd_delay_xyz(
            core_options,
            &sat_xyz,
            &receiver_xyz,
            |xyz| {
                if let Some(lla) = explicit_lla {
                    lla
                } else {
                    match ItrfPositionM::new(xyz[0], xyz[1], xyz[2])
                        .ok()
                        .and_then(|itrf| itrf_to_geodetic(itrf).ok())
                    {
                        Some(g) => [g.lon_rad.to_degrees(), g.lat_rad.to_degrees(), g.height_m],
                        None => [f64::NAN; 3],
                    }
                }
            },
        );
        match result {
            Ok(delay) => {
                *out_delay_m = delay;
                SidereonStatus::Ok
            }
            Err(err) => tropo_core_error(OP, err),
        }
    })
}

/// Hydrostatic and wet troposphere mapping factors at a split-JD `Instant`
/// selecting either Niell or VMF1 mapping (`options` may be NULL for Niell).
/// Delegates to `sidereon_core::atmosphere::troposphere::tropo_mapping`.
///
/// Safety: `options` must be NULL or point to a `SidereonTropoMappingOptionsV1`;
/// `out` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_mapping_factors_with_options(
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    scale: u32,
    jd_whole: f64,
    jd_fraction: f64,
    options: *const SidereonTropoMappingOptionsV1,
    out: *mut SidereonMappingFactors,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_mapping_factors_with_options";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        tropo_mapping_factors_with_options_common(
            OP,
            elevation_rad,
            receiver,
            TropoMappingEpoch {
                scale,
                jd_whole,
                jd_fraction,
            },
            options,
            out,
            ptr::null_mut(),
        )
    })
}

/// Hydrostatic and wet troposphere mapping factors at a split-JD `Instant`
/// with typed low-elevation error detail, selecting either Niell or VMF1
/// mapping (`options` may be NULL for Niell). Delegates to
/// `sidereon_core::atmosphere::troposphere::tropo_mapping`.
///
/// Safety: `options` must be NULL or point to a `SidereonTropoMappingOptionsV1`;
/// `out` and `out_error` must point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_mapping_factors_checked_with_options(
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    scale: u32,
    jd_whole: f64,
    jd_fraction: f64,
    options: *const SidereonTropoMappingOptionsV1,
    out: *mut SidereonMappingFactors,
    out_error: *mut SidereonTropoMappingError,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_mapping_factors_checked_with_options";
    clear_outputs!([out, out_error], [options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out.is_null() && !out_error.is_null() {
            let out_range = c_try!(checked_output_range(OP, out, 1, "out"));
            let err_range = c_try!(checked_output_range(OP, out_error, 1, "out_error"));
            c_try!(reject_overlapping_outputs(
                OP,
                out_range,
                err_range,
                "out",
                "out_error"
            ));
        }
        let _ = c_try!(require_out(out_error, OP, "out_error"));
        tropo_mapping_factors_with_options_common(
            OP,
            elevation_rad,
            receiver,
            TropoMappingEpoch {
                scale,
                jd_whole,
                jd_fraction,
            },
            options,
            out,
            out_error,
        )
    })
}

/// Zenith hydrostatic and wet troposphere delay for a receiver and surface met.
/// Delegates to sidereon_core::atmosphere::troposphere::tropo_zenith, selecting
/// the model (Saastamoinen) as a parameter to the core call rather than baking it
/// into this name. receiver latitude/longitude are radians, height meters.
///
/// Safety: receiver and met must point to their structs; out must point to a
/// SidereonZenithDelay.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_zenith_delay(
    receiver: SidereonGeodetic,
    met: *const SidereonMet,
    out: *mut SidereonZenithDelay,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_tropo_zenith_delay", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_tropo_zenith_delay", "out"));
        *out = SidereonZenithDelay {
            dry_m: 0.0,
            wet_m: 0.0,
        };
        let receiver = c_try!(tropo_receiver(
            "sidereon_tropo_zenith_delay",
            "receiver",
            receiver
        ));
        let met = c_try!(require_ref(met, "sidereon_tropo_zenith_delay", "met"));
        let met = c_try!(met_from_c("sidereon_tropo_zenith_delay", met));
        match sidereon_core::atmosphere::troposphere::tropo_zenith(
            sidereon_core::atmosphere::troposphere::TropoModel::Saastamoinen,
            receiver,
            met,
        ) {
            Ok(z) => {
                *out = SidereonZenithDelay {
                    dry_m: z.dry_m,
                    wet_m: z.wet_m,
                };
                SidereonStatus::Ok
            }
            Err(err) => tropo_core_error("sidereon_tropo_zenith_delay", err),
        }
    })
}

/// Hydrostatic and wet troposphere mapping factors at an elevation. Delegates to
/// sidereon_core::atmosphere::troposphere::tropo_mapping, selecting the model
/// (Niell) as a parameter to the core call rather than baking it into this name.
/// The epoch is a split Julian date in the given SidereonTimeScale.
///
/// Safety: out must point to a SidereonMappingFactors.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_mapping_factors(
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    scale: u32,
    jd_whole: f64,
    jd_fraction: f64,
    out: *mut SidereonMappingFactors,
) -> SidereonStatus {
    engine_error_operation_boundary(
        "sidereon_tropo_mapping_factors",
        SidereonStatus::Panic,
        || {
            tropo_mapping_factors_common(
                "sidereon_tropo_mapping_factors",
                elevation_rad,
                receiver,
                TropoMappingEpoch {
                    scale,
                    jd_whole,
                    jd_fraction,
                },
                out,
                ptr::null_mut(),
            )
        },
    )
}

/// Hydrostatic and wet mapping factors with typed low-elevation error detail.
///
/// Safety: out must point to a SidereonMappingFactors; out_error must point to
/// a SidereonTropoMappingError.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_mapping_factors_checked(
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    scale: u32,
    jd_whole: f64,
    jd_fraction: f64,
    out: *mut SidereonMappingFactors,
    out_error: *mut SidereonTropoMappingError,
) -> SidereonStatus {
    clear_outputs!([out, out_error], []);
    engine_error_operation_boundary(
        "sidereon_tropo_mapping_factors_checked",
        SidereonStatus::Panic,
        || {
            let _ = c_try!(require_out(
                out_error,
                "sidereon_tropo_mapping_factors_checked",
                "out_error"
            ));
            tropo_mapping_factors_common(
                "sidereon_tropo_mapping_factors_checked",
                elevation_rad,
                receiver,
                TropoMappingEpoch {
                    scale,
                    jd_whole,
                    jd_fraction,
                },
                out,
                out_error,
            )
        },
    )
}

/// Total slant troposphere delay in meters (Saastamoinen zenith, Niell mapping).
/// Delegates to sidereon_core::atmosphere::troposphere::tropo_slant, which
/// composes the zenith and mapping models internally.
///
/// Safety: met must point to a SidereonMet; out must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_slant_delay(
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    met: *const SidereonMet,
    scale: u32,
    jd_whole: f64,
    jd_fraction: f64,
    out: *mut f64,
) -> SidereonStatus {
    engine_error_operation_boundary("sidereon_tropo_slant_delay", SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, "sidereon_tropo_slant_delay", "out"));
        *out = 0.0;
        let receiver = c_try!(tropo_receiver(
            "sidereon_tropo_slant_delay",
            "receiver",
            receiver
        ));
        let met = c_try!(require_ref(met, "sidereon_tropo_slant_delay", "met"));
        let met = c_try!(met_from_c("sidereon_tropo_slant_delay", met));
        let epoch = c_try!(instant_from_jd_c(
            "sidereon_tropo_slant_delay",
            scale,
            jd_whole,
            jd_fraction
        ));
        match sidereon_core::atmosphere::troposphere::tropo_slant(
            elevation_rad,
            receiver,
            met,
            epoch,
        ) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => tropo_core_error("sidereon_tropo_slant_delay", err),
        }
    })
}

/// Troposphere mapping function selector for versioned mapping options.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonTropoMappingModel {
    /// Niell (1996) mapping functions (NMF).
    Niell = 0,
    /// Vienna Mapping Function 1 (VMF1, Boehm 2006) site-wise form. Each factor is
    /// the exact value of the published equations, rounded once.
    Vmf1 = 1,
}

/// ABI version for `SidereonTropoMappingOptionsV1`.
pub const SIDEREON_TROPO_MAPPING_OPTIONS_V1_ABI: u32 = 1;

/// Versioned troposphere mapping options. Initialize with
/// `sidereon_tropo_mapping_options_v1_init` before overriding fields.
/// `vmf1_ah` and `vmf1_aw` are read only when `model == SIDEREON_TROPO_MAPPING_MODEL_VMF1`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTropoMappingOptionsV1 {
    /// ABI version; must be `SIDEREON_TROPO_MAPPING_OPTIONS_V1_ABI` (1).
    pub abi_version: u32,
    /// Mapping model selector (`SidereonTropoMappingModel`).
    pub model: u32,
    /// Hydrostatic `a` coefficient for VMF1 (read only when `model == Vmf1`).
    pub vmf1_ah: f64,
    /// Wet `a` coefficient for VMF1 (read only when `model == Vmf1`).
    pub vmf1_aw: f64,
}

/// Initialize versioned troposphere mapping options with the engine default
/// (Niell mapping).
///
/// Safety: `out_options` must point to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_mapping_options_v1_init(
    out_options: *mut SidereonTropoMappingOptionsV1,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_mapping_options_v1_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out_options = c_try!(require_out(out_options, OP, "out_options"));
        *out_options = SidereonTropoMappingOptionsV1 {
            abi_version: SIDEREON_TROPO_MAPPING_OPTIONS_V1_ABI,
            model: SidereonTropoMappingModel::Niell as u32,
            vmf1_ah: 0.0,
            vmf1_aw: 0.0,
        };
        SidereonStatus::Ok
    })
}

/// Hydrostatic and wet troposphere mapping factors at an RTKLIB epoch.
/// `options` may be NULL for Niell mapping. Delegates to
/// `sidereon_core::atmosphere::troposphere::tropo_mapping_at_rtklib_epoch`.
///
/// Safety: `options` must be NULL or point to a `SidereonTropoMappingOptionsV1`;
/// `out` must point to a `SidereonMappingFactors`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_mapping_factors_at_rtklib_epoch(
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    epoch: SidereonRtklibEpoch,
    options: *const SidereonTropoMappingOptionsV1,
    out: *mut SidereonMappingFactors,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_mapping_factors_at_rtklib_epoch";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        tropo_mapping_factors_at_rtklib_epoch_common(
            OP,
            elevation_rad,
            receiver,
            epoch,
            options,
            out,
            ptr::null_mut(),
        )
    })
}

/// Hydrostatic and wet troposphere mapping factors at an RTKLIB epoch with
/// typed low-elevation error detail. `options` may be NULL for Niell mapping.
/// Delegates to `sidereon_core::atmosphere::troposphere::tropo_mapping_at_rtklib_epoch`.
///
/// Safety: `options` must be NULL or point to a `SidereonTropoMappingOptionsV1`;
/// `out` and `out_error` must point to disjoint writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    epoch: SidereonRtklibEpoch,
    options: *const SidereonTropoMappingOptionsV1,
    out: *mut SidereonMappingFactors,
    out_error: *mut SidereonTropoMappingError,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_mapping_factors_checked_at_rtklib_epoch";
    clear_outputs!([out, out_error], [options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        if !out.is_null() && !out_error.is_null() {
            let out_range = c_try!(checked_output_range(OP, out, 1, "out"));
            let err_range = c_try!(checked_output_range(OP, out_error, 1, "out_error"));
            c_try!(reject_overlapping_outputs(
                OP,
                out_range,
                err_range,
                "out",
                "out_error"
            ));
        }
        let _ = c_try!(require_out(out_error, OP, "out_error"));
        tropo_mapping_factors_at_rtklib_epoch_common(
            OP,
            elevation_rad,
            receiver,
            epoch,
            options,
            out,
            out_error,
        )
    })
}

/// Total slant troposphere delay in meters (Saastamoinen zenith, Niell mapping)
/// at an RTKLIB epoch. Delegates to
/// `sidereon_core::atmosphere::troposphere::tropo_slant_at_rtklib_epoch`.
///
/// Safety: `met` must point to a `SidereonMet`; `out` must point to a double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tropo_slant_delay_at_rtklib_epoch(
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    met: *const SidereonMet,
    epoch: SidereonRtklibEpoch,
    out: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_tropo_slant_delay_at_rtklib_epoch";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = 0.0;
        let receiver = c_try!(tropo_receiver(OP, "receiver", receiver));
        let met = c_try!(require_ref(met, OP, "met"));
        let met = c_try!(met_from_c(OP, met));
        let epoch = c_try!(tropo_rtklib_epoch_from_c(OP, "epoch", epoch));
        match sidereon_core::atmosphere::troposphere::tropo_slant_at_rtklib_epoch(
            elevation_rad,
            receiver,
            met,
            epoch,
        ) {
            Ok(v) => {
                *out = v;
                SidereonStatus::Ok
            }
            Err(err) => tropo_core_error(OP, err),
        }
    })
}

pub(crate) fn tropo_mapping_model_from_c(
    fn_name: &str,
    model: u32,
    vmf1_ah: f64,
    vmf1_aw: f64,
) -> Result<MappingModel, SidereonStatus> {
    match model {
        v if v == SidereonTropoMappingModel::Niell as u32 => Ok(MappingModel::Niell),
        v if v == SidereonTropoMappingModel::Vmf1 as u32 => Ok(MappingModel::Vmf1 {
            ah: vmf1_ah,
            aw: vmf1_aw,
        }),
        other => {
            set_last_error(format!("{fn_name}: unknown tropo mapping model {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

unsafe fn tropo_mapping_options_from_c(
    fn_name: &str,
    options: *const SidereonTropoMappingOptionsV1,
) -> Result<MappingModel, SidereonStatus> {
    let Some(opts) = options.as_ref() else {
        return Ok(MappingModel::Niell);
    };
    if opts.abi_version != SIDEREON_TROPO_MAPPING_OPTIONS_V1_ABI {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonTropoMappingOptionsV1 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    tropo_mapping_model_from_c(fn_name, opts.model, opts.vmf1_ah, opts.vmf1_aw)
}

fn tropo_rtklib_epoch_from_c(
    fn_name: &str,
    arg_name: &str,
    epoch: SidereonRtklibEpoch,
) -> Result<sidereon_core::astro::time::RtklibEpoch, SidereonStatus> {
    rtklib_epoch_from_c(fn_name, arg_name, epoch).map_err(|_| {
        let reason = if !epoch.fraction_s.is_finite() {
            "epoch.fraction not finite"
        } else {
            "epoch.fraction out of range"
        };
        tropo_core_error(fn_name, sidereon_core::Error::InvalidInput(reason.into()))
    })
}

unsafe fn tropo_mapping_factors_at_rtklib_epoch_common(
    fn_name: &str,
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    epoch: SidereonRtklibEpoch,
    options: *const SidereonTropoMappingOptionsV1,
    out: *mut SidereonMappingFactors,
    out_error: *mut SidereonTropoMappingError,
) -> SidereonStatus {
    let out = c_try!(require_out(out, fn_name, "out"));
    *out = SidereonMappingFactors { dry: 0.0, wet: 0.0 };
    if !out_error.is_null() {
        *out_error = zero_tropo_mapping_error(elevation_rad);
    }
    let set_invalid_input = |status: SidereonStatus| {
        if !out_error.is_null() {
            *out_error = invalid_input_tropo_mapping_error(elevation_rad);
        }
        status
    };
    let model = match tropo_mapping_options_from_c(fn_name, options) {
        Ok(model) => model,
        Err(status) => return set_invalid_input(status),
    };
    let receiver = match tropo_receiver(fn_name, "receiver", receiver) {
        Ok(receiver) => receiver,
        Err(status) => return set_invalid_input(status),
    };
    let epoch = match tropo_rtklib_epoch_from_c(fn_name, "epoch", epoch) {
        Ok(epoch) => epoch,
        Err(status) => return set_invalid_input(status),
    };
    match sidereon_core::atmosphere::troposphere::tropo_mapping_at_rtklib_epoch(
        model,
        elevation_rad,
        receiver,
        epoch,
    ) {
        Ok(m) => {
            *out = SidereonMappingFactors {
                dry: m.dry,
                wet: m.wet,
            };
            SidereonStatus::Ok
        }
        Err(err) => {
            if !out_error.is_null() {
                *out_error = classify_tropo_mapping_error(elevation_rad, &err);
            }
            tropo_core_error(fn_name, err)
        }
    }
}

fn met_from_c(
    fn_name: &str,
    met: &SidereonMet,
) -> Result<sidereon_core::atmosphere::troposphere::Met, SidereonStatus> {
    sidereon_core::atmosphere::troposphere::Met::new(
        met.pressure_hpa,
        met.temperature_k,
        met.relative_humidity,
    )
    .map_err(|err| tropo_core_error(fn_name, err))
}

fn instant_from_jd_c(
    fn_name: &str,
    scale: u32,
    jd_whole: f64,
    jd_fraction: f64,
) -> Result<Instant, SidereonStatus> {
    let scale = time_scale_from_c_code(fn_name, "scale", scale)?;
    // The accepted range of the two parts stays that of `JulianDateSplit::new`.
    sidereon_core::astro::time::JulianDateSplit::new(jd_whole, jd_fraction)
        .map_err(|err| tropo_time_error(fn_name, err))?;
    sidereon_core::astro::time::instant_from_julian_date_split(scale, jd_whole, jd_fraction)
        .map_err(|err| {
            let message = format!("{fn_name}: {err}");
            crate::engine_error::time_conversion_error(fn_name, err, message)
        })
}

fn zero_tropo_mapping_error(elevation_rad: f64) -> SidereonTropoMappingError {
    SidereonTropoMappingError {
        kind: SidereonTropoMappingErrorKind::None as u32,
        elevation_rad,
        min_elevation_rad: sidereon_core::atmosphere::troposphere::NIELL_MIN_MAPPING_ELEVATION_RAD,
    }
}

fn invalid_input_tropo_mapping_error(elevation_rad: f64) -> SidereonTropoMappingError {
    SidereonTropoMappingError {
        kind: SidereonTropoMappingErrorKind::InvalidInput as u32,
        elevation_rad,
        min_elevation_rad: sidereon_core::atmosphere::troposphere::NIELL_MIN_MAPPING_ELEVATION_RAD,
    }
}

fn classify_tropo_mapping_error(
    elevation_rad: f64,
    error: &sidereon_core::Error,
) -> SidereonTropoMappingError {
    let min_elevation_rad = sidereon_core::atmosphere::troposphere::NIELL_MIN_MAPPING_ELEVATION_RAD;
    let kind = match error {
        sidereon_core::Error::InvalidInput(msg)
            if msg == "elevation_rad below mapping validity" =>
        {
            SidereonTropoMappingErrorKind::LowElevation
        }
        _ => SidereonTropoMappingErrorKind::InvalidInput,
    };
    SidereonTropoMappingError {
        kind: kind as u32,
        elevation_rad,
        min_elevation_rad,
    }
}

struct TropoMappingEpoch {
    scale: u32,
    jd_whole: f64,
    jd_fraction: f64,
}

unsafe fn tropo_mapping_factors_common(
    fn_name: &str,
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    epoch: TropoMappingEpoch,
    out: *mut SidereonMappingFactors,
    out_error: *mut SidereonTropoMappingError,
) -> SidereonStatus {
    tropo_mapping_factors_with_options_common(
        fn_name,
        elevation_rad,
        receiver,
        epoch,
        ptr::null(),
        out,
        out_error,
    )
}

unsafe fn tropo_mapping_factors_with_options_common(
    fn_name: &str,
    elevation_rad: f64,
    receiver: SidereonGeodetic,
    epoch: TropoMappingEpoch,
    options: *const SidereonTropoMappingOptionsV1,
    out: *mut SidereonMappingFactors,
    out_error: *mut SidereonTropoMappingError,
) -> SidereonStatus {
    let out = c_try!(require_out(out, fn_name, "out"));
    *out = SidereonMappingFactors { dry: 0.0, wet: 0.0 };
    if !out_error.is_null() {
        *out_error = zero_tropo_mapping_error(elevation_rad);
    }
    let set_invalid_input = |status: SidereonStatus| {
        if !out_error.is_null() {
            *out_error = invalid_input_tropo_mapping_error(elevation_rad);
        }
        status
    };
    let model = match tropo_mapping_options_from_c(fn_name, options) {
        Ok(model) => model,
        Err(status) => return set_invalid_input(status),
    };
    let receiver = match tropo_receiver(fn_name, "receiver", receiver) {
        Ok(receiver) => receiver,
        Err(status) => return set_invalid_input(status),
    };
    let epoch = match instant_from_jd_c(fn_name, epoch.scale, epoch.jd_whole, epoch.jd_fraction) {
        Ok(epoch) => epoch,
        Err(status) => return set_invalid_input(status),
    };
    match sidereon_core::atmosphere::troposphere::tropo_mapping(
        model,
        elevation_rad,
        receiver,
        epoch,
    ) {
        Ok(m) => {
            *out = SidereonMappingFactors {
                dry: m.dry,
                wet: m.wet,
            };
            SidereonStatus::Ok
        }
        Err(err) => {
            if !out_error.is_null() {
                *out_error = classify_tropo_mapping_error(elevation_rad, &err);
            }
            tropo_core_error(fn_name, err)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn latest_tropo_error() -> serde_json::Value {
        let mut info = std::mem::MaybeUninit::<SidereonEngineErrorInfo>::uninit();
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(info.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let info = unsafe { info.assume_init() };
        assert_eq!(info.family, SidereonEngineErrorFamily::Atmosphere);

        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    std::ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, 0);
        assert_eq!(required, info.payload_len);
        let mut bytes = vec![0; required];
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
    }

    fn assert_core_invalid_input_detail(operation: &str, message: &str) {
        let envelope = latest_tropo_error();
        assert_eq!(envelope["family"], "atmosphere");
        assert_eq!(envelope["operation"], operation);
        assert_eq!(envelope["error"]["kind"], "invalid_input");
        assert_eq!(envelope["schema_version"], 1);
        assert_eq!(envelope["error"].as_object().unwrap().len(), 2);
        assert_eq!(envelope["error"]["fields"]["message"], message);
    }

    fn assert_input_detail(operation: &str, kind: &str, field: &str, reason: &str) {
        let envelope = latest_tropo_error();
        assert_eq!(envelope["family"], "atmosphere");
        assert_eq!(envelope["operation"], operation);
        assert_eq!(envelope["error"]["kind"], kind);
        assert_eq!(envelope["error"]["field"], field);
        assert_eq!(envelope["error"]["reason"], reason);
        assert_eq!(envelope["schema_version"], 1);
        assert_eq!(envelope["error"].as_object().unwrap().len(), 4);
        assert!(!envelope["error"]["message"].as_str().unwrap().is_empty());
    }

    #[test]
    fn public_troposphere_producers_retain_complete_core_refusals() {
        let receiver = SidereonGeodetic {
            lat_rad: 0.5,
            lon_rad: 0.1,
            height_m: 100.0,
        };
        let invalid_met = SidereonMet {
            pressure_hpa: -1.0,
            temperature_k: 288.15,
            relative_humidity: 0.5,
        };
        let mut zenith = SidereonZenithDelay {
            dry_m: 0.0,
            wet_m: 0.0,
        };
        assert_eq!(
            unsafe { sidereon_tropo_zenith_delay(receiver, &invalid_met, &mut zenith) },
            SidereonStatus::InvalidArgument
        );
        assert_core_invalid_input_detail(
            "sidereon_tropo_zenith_delay",
            "pressure_hpa not positive",
        );

        let invalid_receiver = SidereonGeodetic {
            lat_rad: 2.0,
            lon_rad: 0.1,
            height_m: 100.0,
        };
        assert_eq!(
            unsafe { sidereon_tropo_zenith_delay(invalid_receiver, &invalid_met, &mut zenith) },
            SidereonStatus::InvalidArgument
        );
        assert_input_detail(
            "sidereon_tropo_zenith_delay",
            "frame_value_invalid_input",
            "lat_rad",
            "must be in [-pi/2, pi/2]",
        );

        let mut mapping = SidereonMappingFactors { dry: 0.0, wet: 0.0 };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors(
                    1.0_f64.to_radians(),
                    receiver,
                    4,
                    2_451_545.0,
                    0.0,
                    &mut mapping,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_core_invalid_input_detail(
            "sidereon_tropo_mapping_factors",
            "elevation_rad below mapping validity",
        );

        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors(
                    45.0_f64.to_radians(),
                    receiver,
                    4,
                    f64::INFINITY,
                    0.0,
                    &mut mapping,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_input_detail(
            "sidereon_tropo_mapping_factors",
            "time_model_invalid_input",
            "jd_whole",
            "must be finite",
        );
    }

    #[test]
    fn tropo_at_rtklib_epoch_matches_engine_bitwise_and_error_paths() {
        let receiver = SidereonGeodetic {
            lat_rad: 49.144_f64.to_radians(),
            lon_rad: 12.879_f64.to_radians(),
            height_m: 666.0,
        };
        let core_receiver =
            Wgs84Geodetic::new(receiver.lat_rad, receiver.lon_rad, receiver.height_m).unwrap();
        let met = SidereonMet {
            pressure_hpa: 940.2,
            temperature_k: 281.7,
            relative_humidity: 0.65,
        };
        let core_met =
            Met::new(met.pressure_hpa, met.temperature_k, met.relative_humidity).unwrap();
        let core_epoch = sidereon_core::astro::time::RtklibEpoch::from_civil(
            2020,
            6,
            25,
            4,
            15,
            12.345_678_901_234,
        )
        .unwrap();
        let c_epoch = rtklib_epoch_to_c(core_epoch);
        let el = 25.0_f64.to_radians();

        // Niell via NULL options and via explicit options with non-finite inactive VMF1 fields.
        let expected_niell = sidereon_core::atmosphere::troposphere::tropo_mapping_at_rtklib_epoch(
            MappingModel::Niell,
            el,
            core_receiver,
            core_epoch,
        )
        .unwrap();
        let mut out_niell = SidereonMappingFactors { dry: 0.0, wet: 0.0 };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_at_rtklib_epoch(
                    el,
                    receiver,
                    c_epoch,
                    ptr::null(),
                    &mut out_niell,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_niell.dry.to_bits(), expected_niell.dry.to_bits());
        assert_eq!(out_niell.wet.to_bits(), expected_niell.wet.to_bits());

        let mut opts = std::mem::MaybeUninit::<SidereonTropoMappingOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_tropo_mapping_options_v1_init(opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut opts = unsafe { opts.assume_init() };
        opts.vmf1_ah = f64::NAN;
        opts.vmf1_aw = -1.0;
        let mut out_niell_opts = SidereonMappingFactors { dry: 0.0, wet: 0.0 };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_at_rtklib_epoch(
                    el,
                    receiver,
                    c_epoch,
                    &opts,
                    &mut out_niell_opts,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_niell_opts.dry.to_bits(), expected_niell.dry.to_bits());
        assert_eq!(out_niell_opts.wet.to_bits(), expected_niell.wet.to_bits());

        // VMF1 bit-exact match.
        let vmf1_ah = 0.001_232_03;
        let vmf1_aw = 0.000_556_5;
        let expected_vmf1 = sidereon_core::atmosphere::troposphere::tropo_mapping_at_rtklib_epoch(
            MappingModel::Vmf1 {
                ah: vmf1_ah,
                aw: vmf1_aw,
            },
            el,
            core_receiver,
            core_epoch,
        )
        .unwrap();
        opts.model = SidereonTropoMappingModel::Vmf1 as u32;
        opts.vmf1_ah = vmf1_ah;
        opts.vmf1_aw = vmf1_aw;
        let mut out_vmf1 = SidereonMappingFactors { dry: 0.0, wet: 0.0 };
        let mut out_err = zero_tropo_mapping_error(0.0);
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                    el,
                    receiver,
                    c_epoch,
                    &opts,
                    &mut out_vmf1,
                    &mut out_err,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_vmf1.dry.to_bits(), expected_vmf1.dry.to_bits());
        assert_eq!(out_vmf1.wet.to_bits(), expected_vmf1.wet.to_bits());
        assert_eq!(out_err.kind, SidereonTropoMappingErrorKind::None as u32);

        // Slant delay bit-exact match.
        let expected_slant = sidereon_core::atmosphere::troposphere::tropo_slant_at_rtklib_epoch(
            el,
            core_receiver,
            core_met,
            core_epoch,
        )
        .unwrap();
        let mut out_slant = 0.0;
        assert_eq!(
            unsafe {
                sidereon_tropo_slant_delay_at_rtklib_epoch(
                    el,
                    receiver,
                    &met,
                    c_epoch,
                    &mut out_slant,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_slant.to_bits(), expected_slant.to_bits());

        // Low elevation checked error.
        let low_el = 1.0_f64.to_radians();
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                    low_el,
                    receiver,
                    c_epoch,
                    ptr::null(),
                    &mut out_niell,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::LowElevation as u32
        );
        assert_core_invalid_input_detail(
            "sidereon_tropo_mapping_factors_checked_at_rtklib_epoch",
            "elevation_rad below mapping validity",
        );

        // Invalid VMF1 coefficient.
        opts.vmf1_ah = -0.01;
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_at_rtklib_epoch(
                    el,
                    receiver,
                    c_epoch,
                    &opts,
                    &mut out_vmf1,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_core_invalid_input_detail(
            "sidereon_tropo_mapping_factors_at_rtklib_epoch",
            "mapping.vmf1.ah not positive",
        );

        // Invalid fraction in RTKLIB epoch.
        let bad_epoch = SidereonRtklibEpoch {
            whole_j2000_s: 0,
            fraction_s: 1.5,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_slant_delay_at_rtklib_epoch(
                    el,
                    receiver,
                    &met,
                    bad_epoch,
                    &mut out_slant,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_core_invalid_input_detail(
            "sidereon_tropo_slant_delay_at_rtklib_epoch",
            "epoch.fraction out of range",
        );

        // Pre-engine validation error (bad ABI version) clears prior engine error.
        let bad_opts = SidereonTropoMappingOptionsV1 {
            abi_version: 99,
            model: SidereonTropoMappingModel::Niell as u32,
            vmf1_ah: 0.0,
            vmf1_aw: 0.0,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_at_rtklib_epoch(
                    el,
                    receiver,
                    c_epoch,
                    &bad_opts,
                    &mut out_niell,
                )
            },
            SidereonStatus::InvalidArgument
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
    }

    #[test]
    fn tropo_mapping_factors_checked_at_rtklib_epoch_classifies_all_errors() {
        const OP: &str = "sidereon_tropo_mapping_factors_checked_at_rtklib_epoch";
        let receiver = SidereonGeodetic {
            lat_rad: 49.144_f64.to_radians(),
            lon_rad: 12.879_f64.to_radians(),
            height_m: 666.0,
        };
        let core_epoch = sidereon_core::astro::time::RtklibEpoch::from_civil(
            2020,
            6,
            25,
            4,
            15,
            12.345_678_901_234,
        )
        .unwrap();
        let c_epoch = rtklib_epoch_to_c(core_epoch);
        let valid_el = 25.0_f64.to_radians();
        let low_el = 1.0_f64.to_radians();
        let min_el = sidereon_core::atmosphere::troposphere::NIELL_MIN_MAPPING_ELEVATION_RAD;

        let mut out = SidereonMappingFactors { dry: 0.0, wet: 0.0 };
        let mut out_err = zero_tropo_mapping_error(0.0);

        // (a) Invalid VMF1 ah/aw combined with 1-degree elevation must report InvalidInput
        // matching core's validation order (model validated before elevation).
        let invalid_vmf1_cases = [
            (-0.01, 0.000_556_5, "mapping.vmf1.ah not positive"),
            (f64::NAN, 0.000_556_5, "mapping.vmf1.ah not finite"),
            (0.001_232_03, -0.01, "mapping.vmf1.aw not positive"),
            (0.001_232_03, f64::NAN, "mapping.vmf1.aw not finite"),
        ];
        for (vmf1_ah, vmf1_aw, expected_msg) in invalid_vmf1_cases {
            let opts = SidereonTropoMappingOptionsV1 {
                abi_version: SIDEREON_TROPO_MAPPING_OPTIONS_V1_ABI,
                model: SidereonTropoMappingModel::Vmf1 as u32,
                vmf1_ah,
                vmf1_aw,
            };
            assert_eq!(
                unsafe {
                    sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                        low_el,
                        receiver,
                        c_epoch,
                        &opts,
                        &mut out,
                        &mut out_err,
                    )
                },
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                out_err.kind,
                SidereonTropoMappingErrorKind::InvalidInput as u32
            );
            assert_eq!(out_err.elevation_rad.to_bits(), low_el.to_bits());
            assert_eq!(out_err.min_elevation_rad.to_bits(), min_el.to_bits());
            assert_core_invalid_input_detail(OP, expected_msg);
        }

        // Valid VMF1 coefficients with 1-degree elevation still report LowElevation.
        let valid_vmf1 = SidereonTropoMappingOptionsV1 {
            abi_version: SIDEREON_TROPO_MAPPING_OPTIONS_V1_ABI,
            model: SidereonTropoMappingModel::Vmf1 as u32,
            vmf1_ah: 0.001_232_03,
            vmf1_aw: 0.000_556_5,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                    low_el,
                    receiver,
                    c_epoch,
                    &valid_vmf1,
                    &mut out,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::LowElevation as u32
        );
        assert_core_invalid_input_detail(OP, "elevation_rad below mapping validity");

        // (b) Pre-core validation errors on epoch, receiver, and options set InvalidInput.
        let bad_epoch_range = SidereonRtklibEpoch {
            whole_j2000_s: 0,
            fraction_s: 1.5,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                    valid_el,
                    receiver,
                    bad_epoch_range,
                    ptr::null(),
                    &mut out,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::InvalidInput as u32
        );
        assert_core_invalid_input_detail(OP, "epoch.fraction out of range");

        let bad_epoch_nan = SidereonRtklibEpoch {
            whole_j2000_s: 0,
            fraction_s: f64::NAN,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                    valid_el,
                    receiver,
                    bad_epoch_nan,
                    ptr::null(),
                    &mut out,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::InvalidInput as u32
        );
        assert_core_invalid_input_detail(OP, "epoch.fraction not finite");

        let bad_receiver = SidereonGeodetic {
            lat_rad: 2.0,
            lon_rad: 0.1,
            height_m: 100.0,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                    valid_el,
                    bad_receiver,
                    c_epoch,
                    ptr::null(),
                    &mut out,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::InvalidInput as u32
        );
        assert_input_detail(
            OP,
            "frame_value_invalid_input",
            "lat_rad",
            "must be in [-pi/2, pi/2]",
        );

        let bad_abi = SidereonTropoMappingOptionsV1 {
            abi_version: 99,
            model: SidereonTropoMappingModel::Niell as u32,
            vmf1_ah: 0.0,
            vmf1_aw: 0.0,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                    valid_el,
                    receiver,
                    c_epoch,
                    &bad_abi,
                    &mut out,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::InvalidInput as u32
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

        let unknown_model = SidereonTropoMappingOptionsV1 {
            abi_version: SIDEREON_TROPO_MAPPING_OPTIONS_V1_ABI,
            model: 99,
            vmf1_ah: 0.0,
            vmf1_aw: 0.0,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_at_rtklib_epoch(
                    valid_el,
                    receiver,
                    c_epoch,
                    &unknown_model,
                    &mut out,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::InvalidInput as u32
        );

        // Checked Julian-date entry also sets InvalidInput on pre-core validation errors.
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked(
                    valid_el,
                    bad_receiver,
                    4,
                    2_451_545.0,
                    0.0,
                    &mut out,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::InvalidInput as u32
        );
    }

    #[test]
    fn zwd_zenith_slant_xyz_and_split_jd_vmf1_match_engine_bitwise() {
        use sidereon_core::atmosphere::troposphere::{
            tropo_mapping, tropo_zenith, tropo_zwd_delay_xyz, zwd_zenith_wet_delay, AltitudeClamp,
            MappingModel, Met, TropoModel, ZwdEpoch, ZwdProfile, ZwdSlantOptions,
        };

        let receiver = SidereonGeodetic {
            lat_rad: 47.0_f64.to_radians(),
            lon_rad: 11.0_f64.to_radians(),
            height_m: 1250.0,
        };
        let core_receiver =
            Wgs84Geodetic::new(receiver.lat_rad, receiver.lon_rad, receiver.height_m).unwrap();
        let met = SidereonMet {
            pressure_hpa: 875.0,
            temperature_k: 280.0,
            relative_humidity: 0.65,
        };
        let core_met =
            Met::new(met.pressure_hpa, met.temperature_k, met.relative_humidity).unwrap();

        // 1. TropoModel::ZwdAltitudeScaled with non-default ZwdProfile matches engine bit-for-bit.
        let mut zopts = std::mem::MaybeUninit::<SidereonTropoZenithOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_tropo_zenith_options_v1_init(zopts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut zopts = unsafe { zopts.assume_init() };
        zopts.model = SidereonTropoZenithModel::ZwdAltitudeScaled as u32;
        zopts.zwd_profile = SidereonZwdProfile {
            altitude_clamp: SidereonZwdAltitudeClamp {
                min_m: -200.0,
                max_m: 8500.0,
            },
            sea_level_zenith_wet_delay_m: 0.31,
            wet_scale_height_m: 2200.0,
        };
        let core_profile = ZwdProfile {
            altitude_clamp: AltitudeClamp {
                min_m: -200.0,
                max_m: 8500.0,
            },
            sea_level_zenith_wet_delay_m: 0.31,
            wet_scale_height_m: 2200.0,
        };
        let expected_zwd = tropo_zenith(
            TropoModel::ZwdAltitudeScaled(core_profile),
            core_receiver,
            core_met,
        )
        .unwrap();
        let expected_saas =
            tropo_zenith(TropoModel::Saastamoinen, core_receiver, core_met).unwrap();
        let mut out_zwd = SidereonZenithDelay {
            dry_m: 0.0,
            wet_m: 0.0,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_zenith_delay_with_options(receiver, &met, &zopts, &mut out_zwd)
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_zwd.dry_m.to_bits(), expected_zwd.dry_m.to_bits());
        assert_eq!(out_zwd.wet_m.to_bits(), expected_zwd.wet_m.to_bits());
        assert_ne!(out_zwd.wet_m.to_bits(), expected_saas.wet_m.to_bits());

        // Inactive zwd_profile is not validated when model == Saastamoinen.
        let mut saas_opts = zopts;
        saas_opts.model = SidereonTropoZenithModel::Saastamoinen as u32;
        saas_opts.zwd_profile.wet_scale_height_m = -1.0;
        let mut out_saas = SidereonZenithDelay {
            dry_m: 0.0,
            wet_m: 0.0,
        };
        assert_eq!(
            unsafe {
                sidereon_tropo_zenith_delay_with_options(receiver, &met, &saas_opts, &mut out_saas)
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_saas.dry_m.to_bits(), expected_saas.dry_m.to_bits());
        assert_eq!(out_saas.wet_m.to_bits(), expected_saas.wet_m.to_bits());

        // Invalid ZWD profile when active returns InvalidArgument with Atmosphere error.
        let mut bad_zopts = zopts;
        bad_zopts.zwd_profile.wet_scale_height_m = 0.0;
        assert_eq!(
            unsafe {
                sidereon_tropo_zenith_delay_with_options(receiver, &met, &bad_zopts, &mut out_zwd)
            },
            SidereonStatus::InvalidArgument
        );
        assert_core_invalid_input_detail(
            "sidereon_tropo_zenith_delay_with_options",
            "profile.wet_scale_height_m not positive",
        );

        // 2. Standalone zwd_zenith_wet_delay matches engine bit-for-bit.
        let expected_wet = zwd_zenith_wet_delay(core_profile, 1250.0).unwrap();
        let mut out_wet = 0.0_f64;
        assert_eq!(
            unsafe {
                sidereon_tropo_zwd_zenith_wet_delay(&zopts.zwd_profile, 1250.0, &mut out_wet)
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_wet.to_bits(), expected_wet.to_bits());
        assert_eq!(
            unsafe { sidereon_tropo_zwd_zenith_wet_delay(ptr::null(), 1250.0, &mut out_wet) },
            SidereonStatus::Ok
        );
        assert_eq!(
            out_wet.to_bits(),
            zwd_zenith_wet_delay(ZwdProfile::default(), 1250.0)
                .unwrap()
                .to_bits()
        );

        // 3. tropo_zwd_delay_xyz matches engine bit-for-bit with both explicit LLA and NULL WGS84 LLA.
        let mut slant_opts = std::mem::MaybeUninit::<SidereonZwdSlantOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_zwd_slant_options_v1_init(slant_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut slant_opts = unsafe { slant_opts.assume_init() };
        slant_opts.epoch = SidereonZwdEpoch {
            unix_nanos: 1_700_000_000_000_000_000,
            day_of_year: 185,
        };
        slant_opts.profile = zopts.zwd_profile;

        let sat_xyz = [15_000_000.0_f64, 11_000_000.0, 18_000_000.0];
        let rx_xyz = [4_280_000.0_f64, 830_000.0, 4_640_000.0];
        let custom_lla = [11.0_f64, 47.0, 1250.0];
        let core_slant_opts = ZwdSlantOptions::new(
            ZwdEpoch::new(1_700_000_000_000_000_000, 185).unwrap(),
            core_profile,
        )
        .unwrap();

        let expected_custom =
            tropo_zwd_delay_xyz(core_slant_opts, &sat_xyz, &rx_xyz, |_| custom_lla).unwrap();
        let mut out_slant = 0.0_f64;
        assert_eq!(
            unsafe {
                sidereon_tropo_zwd_delay_xyz(
                    &slant_opts,
                    sat_xyz.as_ptr(),
                    rx_xyz.as_ptr(),
                    custom_lla.as_ptr(),
                    &mut out_slant,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_slant.to_bits(), expected_custom.to_bits());

        let expected_wgs84 = tropo_zwd_delay_xyz(core_slant_opts, &sat_xyz, &rx_xyz, |xyz| {
            let g = itrf_to_geodetic(ItrfPositionM::new(xyz[0], xyz[1], xyz[2]).unwrap()).unwrap();
            [g.lon_rad.to_degrees(), g.lat_rad.to_degrees(), g.height_m]
        })
        .unwrap();
        assert_eq!(
            unsafe {
                sidereon_tropo_zwd_delay_xyz(
                    &slant_opts,
                    sat_xyz.as_ptr(),
                    rx_xyz.as_ptr(),
                    ptr::null(),
                    &mut out_slant,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_slant.to_bits(), expected_wgs84.to_bits());

        // Invalid day_of_year (0) and degenerate sat_xyz report typed Atmosphere errors.
        let mut bad_slant = slant_opts;
        bad_slant.epoch.day_of_year = 0;
        assert_eq!(
            unsafe {
                sidereon_tropo_zwd_delay_xyz(
                    &bad_slant,
                    sat_xyz.as_ptr(),
                    rx_xyz.as_ptr(),
                    ptr::null(),
                    &mut out_slant,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_core_invalid_input_detail(
            "sidereon_tropo_zwd_delay_xyz",
            "day_of_year out of range",
        );

        let zero_sat = [0.0_f64; 3];
        assert_eq!(
            unsafe {
                sidereon_tropo_zwd_delay_xyz(
                    &slant_opts,
                    zero_sat.as_ptr(),
                    rx_xyz.as_ptr(),
                    ptr::null(),
                    &mut out_slant,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_core_invalid_input_detail("sidereon_tropo_zwd_delay_xyz", "sat_xyz degenerate");

        // 4. Split-JD (Instant) VMF1 mapping factors match engine bit-for-bit on both unchecked and checked routes.
        let el_rad = 5.0_f64.to_radians();
        let jd_whole = 2_459_025.5_f64;
        let jd_frac = 0.25_f64;
        let instant = Instant::from_julian_date(
            TimeScale::Gpst,
            sidereon_core::astro::time::JulianDateSplit::new(jd_whole, jd_frac).unwrap(),
        );
        let ah = 0.001_232_03_f64;
        let aw = 0.000_556_5_f64;
        let expected_vmf1 = tropo_mapping(
            MappingModel::Vmf1 { ah, aw },
            el_rad,
            core_receiver,
            instant,
        )
        .unwrap();
        let expected_niell =
            tropo_mapping(MappingModel::Niell, el_rad, core_receiver, instant).unwrap();
        assert_ne!(expected_vmf1.dry.to_bits(), expected_niell.dry.to_bits());

        let mut map_opts = std::mem::MaybeUninit::<SidereonTropoMappingOptionsV1>::uninit();
        assert_eq!(
            unsafe { sidereon_tropo_mapping_options_v1_init(map_opts.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut map_opts = unsafe { map_opts.assume_init() };
        map_opts.model = SidereonTropoMappingModel::Vmf1 as u32;
        map_opts.vmf1_ah = ah;
        map_opts.vmf1_aw = aw;

        let mut out_map = SidereonMappingFactors { dry: 0.0, wet: 0.0 };
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_with_options(
                    el_rad,
                    receiver,
                    time_scale_to_c_code(TimeScale::Gpst),
                    jd_whole,
                    jd_frac,
                    &map_opts,
                    &mut out_map,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_map.dry.to_bits(), expected_vmf1.dry.to_bits());
        assert_eq!(out_map.wet.to_bits(), expected_vmf1.wet.to_bits());

        let mut out_err = zero_tropo_mapping_error(el_rad);
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_with_options(
                    el_rad,
                    receiver,
                    time_scale_to_c_code(TimeScale::Gpst),
                    jd_whole,
                    jd_frac,
                    &map_opts,
                    &mut out_map,
                    &mut out_err,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(out_map.dry.to_bits(), expected_vmf1.dry.to_bits());
        assert_eq!(out_map.wet.to_bits(), expected_vmf1.wet.to_bits());
        assert_eq!(out_err.kind, SidereonTropoMappingErrorKind::None as u32);

        // Low-elevation refusal under split-JD VMF1 reports LowElevation and Atmosphere error.
        let low_el = 1.0_f64.to_radians();
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_with_options(
                    low_el,
                    receiver,
                    time_scale_to_c_code(TimeScale::Gpst),
                    jd_whole,
                    jd_frac,
                    &map_opts,
                    &mut out_map,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::LowElevation as u32
        );
        assert_core_invalid_input_detail(
            "sidereon_tropo_mapping_factors_checked_with_options",
            "elevation_rad below mapping validity",
        );

        // Invalid VMF1 coefficient returns InvalidArgument with InvalidInput error detail.
        let mut bad_map_opts = map_opts;
        bad_map_opts.vmf1_ah = f64::NAN;
        assert_eq!(
            unsafe {
                sidereon_tropo_mapping_factors_checked_with_options(
                    el_rad,
                    receiver,
                    time_scale_to_c_code(TimeScale::Gpst),
                    jd_whole,
                    jd_frac,
                    &bad_map_opts,
                    &mut out_map,
                    &mut out_err,
                )
            },
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out_err.kind,
            SidereonTropoMappingErrorKind::InvalidInput as u32
        );
    }
}
