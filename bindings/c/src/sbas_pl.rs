use super::*;

// --- SBAS protection levels -------------------------------------------------

/// Typed error detail for SBAS protection-level functions.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSbasPlError {
    /// No SBAS protection-level error occurred.
    None = 0,
    /// The geometry does not have enough independent rows.
    InsufficientGeometry = 1,
    /// A matrix operation or covariance projection failed.
    NumericalFailure = 2,
    /// The supplied error model is missing, non-finite, or outside its domain.
    InvalidErrorModel = 3,
    /// Forming the geometry read UT1 outside the UT1 table and the UT1 policy
    /// refused it.
    Ut1OutsideCoverage = 4,
}

/// Fixed SBAS protection-level multipliers.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasKMultipliers {
    /// Horizontal multiplier applied to the horizontal semi-major axis.
    pub k_h: f64,
    /// Vertical multiplier applied to the vertical one-sigma standard deviation.
    pub k_v: f64,
}

/// SBAS protection-level output for one geometry snapshot.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasProtection {
    /// Horizontal protection level, meters.
    pub hpl_m: f64,
    /// Vertical protection level, meters.
    pub vpl_m: f64,
    /// Horizontal one-sigma semi-major axis, meters.
    pub d_major_m: f64,
    /// Vertical one-sigma standard deviation, meters.
    pub sigma_u_m: f64,
    /// East one-sigma standard deviation, meters.
    pub d_east_m: f64,
    /// North one-sigma standard deviation, meters.
    pub d_north_m: f64,
    /// East-north covariance term, square meters.
    pub d_en_m2: f64,
}

/// One satellite row in an SBAS protection geometry snapshot.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasProtectionRow {
    /// Null-terminated satellite token.
    pub sat_id: *const c_char,
    /// Receiver-to-satellite ECEF unit line of sight.
    pub line_of_sight: SidereonLineOfSight,
    /// GNSS system as SidereonGnssSystem.
    pub system: u32,
    /// Elevation angle at the receiver, radians.
    pub elevation_rad: f64,
}

/// SBAS protection geometry input. Arrays are caller-owned.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasProtectionGeometry {
    /// Satellite rows.
    pub rows: *const SidereonSbasProtectionRow,
    /// Number of satellite rows.
    pub row_count: usize,
    /// Receiver WGS84 geodetic position.
    pub receiver: SidereonGeodetic,
    /// Receiver-clock systems as SidereonGnssSystem values.
    pub clock_systems: *const u32,
    /// Number of receiver-clock systems.
    pub clock_system_count: usize,
}

/// One satellite's SBAS one-sigma range-error budget.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasSisError {
    /// Null-terminated satellite token matching a protection geometry row.
    pub sat_id: *const c_char,
    /// Fast and long-term correction residual sigma, meters.
    pub sigma_flt_m: f64,
    /// User ionospheric range-error sigma, meters.
    pub sigma_uire_m: f64,
    /// Airborne receiver noise, divergence, and multipath sigma, meters.
    pub sigma_air_m: f64,
    /// Tropospheric residual sigma, meters.
    pub sigma_tropo_m: f64,
}

/// Index-aligned SBAS error model for protection-level geometry rows.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSbasErrorModel {
    /// Per-satellite range-error rows.
    pub rows: *const SidereonSbasSisError,
    /// Number of range-error rows.
    pub row_count: usize,
}

/// Airborne receiver and multipath contribution model.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAirborneModel {
    /// Receiver noise and code-carrier divergence sigma, meters.
    pub sigma_noise_divergence_m: f64,
}

/// Degradation terms of DO-229 for the SBAS error model, which the caller supplies. They
/// are not derived from the correction store.
///
/// `eps_fc_m` follows from message type 7, the other `eps` terms from type 10,
/// `delta_udre` from type 27 or 28, and `rss_udre` from type 10. The sigma of the fast and
/// long-term corrections is
/// `delta_udre * sigma_udre + eps_fc_m + eps_rrc_m + eps_ltc_m + eps_er_m` with `rss_udre`
/// false, and the root sum square of the same five terms with it true.
///
/// `sidereon_sbas_degradation_params_default` is the case without degradation parameters,
/// 8 m on the UDRE sigma; `sidereon_sbas_degradation_params_none` states that every term is
/// zero. A structure of zeros is refused, since `delta_udre` has to be positive.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonDegradationParams {
    /// Factor of the UDRE sigma from message type 27 or 28, 1 without either message.
    pub delta_udre: f64,
    /// Fast-correction degradation term, meters.
    pub eps_fc_m: f64,
    /// Range-rate-correction degradation term, meters.
    pub eps_rrc_m: f64,
    /// Long-term-correction degradation term, meters.
    pub eps_ltc_m: f64,
    /// En-route degradation term, meters.
    pub eps_er_m: f64,
    /// Ionospheric degradation term, meters. It is added to the GIVE sigma of each grid
    /// point before the interpolation and the obliquity factor, as DO-229 does with
    /// `RSS_iono` 0; with `RSS_iono` 1 the result is an upper bound.
    pub eps_iono_m: f64,
    /// True when the UDRE sigma and its degradation terms are combined by root sum
    /// square, false when they are added.
    pub rss_udre: bool,
}

/// Initialize the precision-approach SBAS K multipliers.
///
/// Safety: out_k must point to writable SidereonSbasKMultipliers storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_k_multipliers_precision_approach(
    out_k: *mut SidereonSbasKMultipliers,
) -> SidereonStatus {
    clear_outputs!([out_k], []);
    ffi_boundary(
        "sidereon_sbas_k_multipliers_precision_approach",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_k,
                "sidereon_sbas_k_multipliers_precision_approach",
                "out_k"
            ));
            *out = sbas_k_to_c(CoreSbasKMultipliers::PRECISION_APPROACH);
            SidereonStatus::Ok
        },
    )
}

/// Initialize the en-route through non-precision-approach SBAS K multipliers.
///
/// Safety: out_k must point to writable SidereonSbasKMultipliers storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_k_multipliers_en_route_npa(
    out_k: *mut SidereonSbasKMultipliers,
) -> SidereonStatus {
    clear_outputs!([out_k], []);
    ffi_boundary(
        "sidereon_sbas_k_multipliers_en_route_npa",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_k,
                "sidereon_sbas_k_multipliers_en_route_npa",
                "out_k"
            ));
            *out = sbas_k_to_c(CoreSbasKMultipliers::EN_ROUTE_NPA);
            SidereonStatus::Ok
        },
    )
}

/// Initialize the AAD-A airborne model.
///
/// Safety: out_model must point to writable SidereonAirborneModel storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_airborne_model_aad_a(
    out_model: *mut SidereonAirborneModel,
) -> SidereonStatus {
    clear_outputs!([out_model], []);
    ffi_boundary(
        "sidereon_sbas_airborne_model_aad_a",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_model,
                "sidereon_sbas_airborne_model_aad_a",
                "out_model"
            ));
            *out = airborne_model_to_c(CoreAirborneModel::aad_a());
            SidereonStatus::Ok
        },
    )
}

/// Initialize degradation terms to the default, the case in which the degradation
/// parameters are not applied: 8 m are added to the UDRE sigma, as ICAO Annex 10
/// (Volume I, Appendix B, 3.5.5.6.2) does for a receiver that applies the corrections
/// without them. `eps_fc_m` is 8, the other terms are zero, `delta_udre` is 1 and
/// `rss_udre` false.
///
/// A caller who computes the terms sets all of them, `eps_fc_m` too. The 8 m stand in
/// `eps_fc_m` and are used with `rss_udre` true as well, as one term of the root sum
/// square, which the Annex does not provide for. If you set `rss_udre` or any term, start
/// from `sidereon_sbas_degradation_params_none`.
///
/// Safety: out_params must point to writable SidereonDegradationParams storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_degradation_params_default(
    out_params: *mut SidereonDegradationParams,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_degradation_params_default";
    clear_outputs!([out_params], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_params, OP, "out_params"));
        *out = degradation_params_to_c(CoreDegradationParams::default());
        SidereonStatus::Ok
    })
}

/// Initialize degradation terms to zero, with `delta_udre` 1: the explicit statement that
/// the caller knows the terms, and that they are zero. Without any knowledge of the terms
/// take `sidereon_sbas_degradation_params_default`, which adds 8 m.
///
/// Safety: out_params must point to writable SidereonDegradationParams storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_degradation_params_none(
    out_params: *mut SidereonDegradationParams,
) -> SidereonStatus {
    clear_outputs!([out_params], []);
    ffi_boundary(
        "sidereon_sbas_degradation_params_none",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_params,
                "sidereon_sbas_degradation_params_none",
                "out_params"
            ));
            *out = degradation_params_to_c(CoreDegradationParams::none());
            SidereonStatus::Ok
        },
    )
}

/// Compute the sigma of the fast and long-term corrections in meters for a UDREI, with the
/// degradation terms combined as SidereonDegradationParams says.
///
/// Refused with SIDEREON_STATUS_INVALID_ARGUMENT are a UDREI without a variance (14, not
/// monitored, 15, do not use, and greater values), invalid terms, and a sigma beyond the
/// range of a double. `delta_udre` has to be positive, the other terms non-negative, all
/// finite. The status is the same for all of them. To tell a satellite that is not
/// monitored from invalid terms, call `sidereon_sbas_udre_variance_m2` first: its
/// `*out_present` is false for 14 and 15, and after a true one only the terms can be the
/// reason. The text of `sidereon_last_error_message` names the reason too.
///
/// Safety: degradation and out_sigma_m must point to their documented storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_sigma_flt_m_for_udrei(
    udrei: u8,
    degradation: *const SidereonDegradationParams,
    out_sigma_m: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sbas_sigma_flt_m_for_udrei",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_sigma_m,
                "sidereon_sbas_sigma_flt_m_for_udrei",
                "out_sigma_m"
            ));
            let sigma = require_ref(
                degradation,
                "sidereon_sbas_sigma_flt_m_for_udrei",
                "degradation",
            )
            .map(|degradation| {
                let terms = degradation_params_from_c(degradation);
                sidereon_core::sbas_pl::sigma_flt_m_for_udrei(udrei, &terms).ok_or_else(|| {
                    if !terms.is_valid() {
                        "invalid degradation: delta_udre has to be positive, the other terms \
                         non-negative, all finite"
                    } else if sidereon_core::sbas::udre_variance_m2_for_udrei(udrei).is_none() {
                        "this udrei has no variance"
                    } else {
                        "the sigma is beyond the range of a double"
                    }
                })
            });
            *out = 0.0;
            match c_try!(sigma) {
                Ok(sigma_m) => {
                    *out = sigma_m;
                    SidereonStatus::Ok
                }
                Err(reason) => {
                    set_last_error(format!("sidereon_sbas_sigma_flt_m_for_udrei: {reason}"));
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Compute SBAS tropospheric residual sigma at an elevation angle. The mapping function is
/// stated for elevations of 5 degrees and more; a lower one is not refused, but its sigma is
/// outside the range of the model.
///
/// Safety: out_sigma_m must point to writable double storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_sigma_tropo_m(
    elevation_rad: f64,
    out_sigma_m: *mut f64,
) -> SidereonStatus {
    ffi_boundary("sidereon_sbas_sigma_tropo_m", SidereonStatus::Panic, || {
        let out = c_try!(require_out(
            out_sigma_m,
            "sidereon_sbas_sigma_tropo_m",
            "out_sigma_m"
        ));
        *out = 0.0;
        match sidereon_core::sbas_pl::sigma_tropo_m(elevation_rad) {
            Some(sigma_m) => {
                *out = sigma_m;
                SidereonStatus::Ok
            }
            None => {
                set_last_error("sidereon_sbas_sigma_tropo_m: invalid elevation_rad");
                SidereonStatus::InvalidArgument
            }
        }
    })
}

/// Compute airborne receiver, divergence, and multipath sigma.
///
/// Safety: model and out_sigma_m must point to their documented storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_airborne_sigma_air_m(
    model: *const SidereonAirborneModel,
    elevation_rad: f64,
    out_sigma_m: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sbas_airborne_sigma_air_m",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_sigma_m,
                "sidereon_sbas_airborne_sigma_air_m",
                "out_sigma_m"
            ));
            let sigma = require_ref(model, "sidereon_sbas_airborne_sigma_air_m", "model")
                .map(|model| airborne_model_from_c(model).sigma_air_m(elevation_rad));
            *out = 0.0;
            match c_try!(sigma) {
                Some(sigma_m) => {
                    *out = sigma_m;
                    SidereonStatus::Ok
                }
                None => {
                    set_last_error("sidereon_sbas_airborne_sigma_air_m: invalid input");
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

/// Compute the total one-sigma range error for one SBAS SIS error row.
///
/// Safety: row and out_sigma_m must point to their documented storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_sis_error_sigma_m(
    row: *const SidereonSbasSisError,
    out_sigma_m: *mut f64,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_sbas_sis_error_sigma_m",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out_sigma_m,
                "sidereon_sbas_sis_error_sigma_m",
                "out_sigma_m"
            ));
            let sigma = require_ref(row, "sidereon_sbas_sis_error_sigma_m", "row")
                .and_then(|row| sbas_sis_error_from_c("sidereon_sbas_sis_error_sigma_m", row))
                .map(|row| row.sigma_m());
            *out = 0.0;
            match c_try!(sigma) {
                Some(sigma_m) => {
                    *out = sigma_m;
                    SidereonStatus::Ok
                }
                None => {
                    set_last_error("sidereon_sbas_sis_error_sigma_m: invalid row");
                    SidereonStatus::InvalidArgument
                }
            }
        },
    )
}

pub(crate) unsafe fn protection_ranges(
    geometry: *const SidereonSbasProtectionGeometry,
    model: *const SidereonSbasErrorModel,
) -> Vec<crate::ByteRange> {
    let mut ranges = Vec::new();
    if let Some(geometry) = geometry.as_ref() {
        ranges.push(crate::byte_range(geometry.rows, geometry.row_count));
        ranges.push(crate::byte_range(
            geometry.clock_systems,
            geometry.clock_system_count,
        ));
    }
    if let Some(model) = model.as_ref() {
        ranges.push(crate::byte_range(model.rows, model.row_count));
    }
    ranges
}

/// Compute SBAS HPL and VPL from protection geometry and range-error rows. A satellite
/// that is there twice is refused as insufficient geometry.
///
/// Safety: geometry, model, out_protection, and out_error must point to their
/// documented storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_protection_levels(
    geometry: *const SidereonSbasProtectionGeometry,
    model: *const SidereonSbasErrorModel,
    k: SidereonSbasKMultipliers,
    out_protection: *mut SidereonSbasProtection,
    out_error: *mut SidereonSbasPlError,
) -> SidereonStatus {
    clear_outputs!(
        [out_protection, out_error],
        [geometry, model],
        [protection_ranges(geometry, model)]
    );
    ffi_boundary(
        "sidereon_sbas_protection_levels",
        SidereonStatus::Panic,
        || {
            let out_protection = c_try!(require_out(
                out_protection,
                "sidereon_sbas_protection_levels",
                "out_protection"
            ));
            let out_error = c_try!(require_out(
                out_error,
                "sidereon_sbas_protection_levels",
                "out_error"
            ));
            let protection_range = c_try!(checked_output_range(
                "sidereon_sbas_protection_levels",
                out_protection,
                1,
                "out_protection"
            ));
            let error_range = c_try!(checked_output_range(
                "sidereon_sbas_protection_levels",
                out_error,
                1,
                "out_error"
            ));
            c_try!(reject_overlapping_outputs(
                "sidereon_sbas_protection_levels",
                protection_range,
                error_range,
                "out_protection",
                "out_error"
            ));
            let inputs = (|| {
                let geometry =
                    *require_ref(geometry, "sidereon_sbas_protection_levels", "geometry")?;
                let model = *require_ref(model, "sidereon_sbas_protection_levels", "model")?;
                let geometry =
                    sbas_protection_geometry_from_c("sidereon_sbas_protection_levels", &geometry)?;
                let model = sbas_error_model_from_c("sidereon_sbas_protection_levels", &model)?;
                Ok((geometry, model))
            })();
            *out_protection = empty_sbas_protection();
            *out_error = SidereonSbasPlError::None;
            let (geometry, model) = c_try!(inputs);
            match core_sbas_protection_levels(&geometry, &model, sbas_k_from_c(k)) {
                Ok(protection) => {
                    *out_protection = sbas_protection_to_c(protection);
                    SidereonStatus::Ok
                }
                Err(err) => {
                    map_sbas_pl_error("sidereon_sbas_protection_levels", err, &mut *out_error)
                }
            }
        },
    )
}

fn sbas_k_to_c(value: CoreSbasKMultipliers) -> SidereonSbasKMultipliers {
    SidereonSbasKMultipliers {
        k_h: value.k_h,
        k_v: value.k_v,
    }
}

fn sbas_k_from_c(value: SidereonSbasKMultipliers) -> CoreSbasKMultipliers {
    CoreSbasKMultipliers {
        k_h: value.k_h,
        k_v: value.k_v,
    }
}

fn sbas_protection_to_c(value: CoreSbasProtection) -> SidereonSbasProtection {
    SidereonSbasProtection {
        hpl_m: value.hpl_m,
        vpl_m: value.vpl_m,
        d_major_m: value.d_major_m,
        sigma_u_m: value.sigma_u_m,
        d_east_m: value.d_east_m,
        d_north_m: value.d_north_m,
        d_en_m2: value.d_en_m2,
    }
}

fn empty_sbas_protection() -> SidereonSbasProtection {
    SidereonSbasProtection {
        hpl_m: 0.0,
        vpl_m: 0.0,
        d_major_m: 0.0,
        sigma_u_m: 0.0,
        d_east_m: 0.0,
        d_north_m: 0.0,
        d_en_m2: 0.0,
    }
}

fn airborne_model_to_c(value: CoreAirborneModel) -> SidereonAirborneModel {
    SidereonAirborneModel {
        sigma_noise_divergence_m: value.sigma_noise_divergence_m,
    }
}

pub(crate) fn airborne_model_from_c(value: &SidereonAirborneModel) -> CoreAirborneModel {
    CoreAirborneModel::new(value.sigma_noise_divergence_m)
}

fn degradation_params_to_c(value: CoreDegradationParams) -> SidereonDegradationParams {
    SidereonDegradationParams {
        delta_udre: value.delta_udre,
        eps_fc_m: value.eps_fc_m,
        eps_rrc_m: value.eps_rrc_m,
        eps_ltc_m: value.eps_ltc_m,
        eps_er_m: value.eps_er_m,
        eps_iono_m: value.eps_iono_m,
        rss_udre: value.rss_udre,
    }
}

pub(crate) fn degradation_params_from_c(
    value: &SidereonDegradationParams,
) -> CoreDegradationParams {
    CoreDegradationParams {
        delta_udre: value.delta_udre,
        eps_fc_m: value.eps_fc_m,
        eps_rrc_m: value.eps_rrc_m,
        eps_ltc_m: value.eps_ltc_m,
        eps_er_m: value.eps_er_m,
        eps_iono_m: value.eps_iono_m,
        rss_udre: value.rss_udre,
    }
}

pub(crate) unsafe fn sbas_protection_geometry_from_c(
    fn_name: &str,
    value: &SidereonSbasProtectionGeometry,
) -> Result<AraimGeometry, SidereonStatus> {
    let rows = require_slice(value.rows, value.row_count, fn_name, "geometry.rows")?;
    let mut parsed_rows = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let id = parse_satellite_token(fn_name, row.sat_id)?;
        let system =
            gnss_system_from_c_code(fn_name, &format!("geometry.rows[{idx}].system"), row.system)?;
        parsed_rows.push(AraimRow {
            id,
            line_of_sight: LineOfSight::new(
                row.line_of_sight.e_x,
                row.line_of_sight.e_y,
                row.line_of_sight.e_z,
            ),
            system,
            elevation_rad: row.elevation_rad,
        });
    }
    let receiver = geodetic_to_wgs84(fn_name, "geometry.receiver", value.receiver)?;
    let raw_systems = require_slice(
        value.clock_systems,
        value.clock_system_count,
        fn_name,
        "geometry.clock_systems",
    )?;
    let mut clock_systems = Vec::with_capacity(raw_systems.len());
    for (idx, &system) in raw_systems.iter().enumerate() {
        clock_systems.push(gnss_system_from_c_code(
            fn_name,
            &format!("geometry.clock_systems[{idx}]"),
            system,
        )?);
    }
    // The caller supplies the rows directly, so no UT1 was read to form them.
    Ok(AraimGeometry {
        rows: parsed_rows,
        receiver,
        clock_systems,
        ut1_degraded: None,
    })
}

unsafe fn sbas_error_model_from_c(
    fn_name: &str,
    value: &SidereonSbasErrorModel,
) -> Result<CoreSbasErrorModel, SidereonStatus> {
    let rows = require_slice(value.rows, value.row_count, fn_name, "model.rows")?;
    let mut out = Vec::with_capacity(rows.len());
    for (idx, row) in rows.iter().enumerate() {
        let id = parse_satellite_token_for_arg(
            fn_name,
            &format!("model.rows[{idx}].sat_id"),
            row.sat_id,
        )?;
        out.push(CoreSbasSisError {
            id,
            sigma_flt_m: row.sigma_flt_m,
            sigma_uire_m: row.sigma_uire_m,
            sigma_air_m: row.sigma_air_m,
            sigma_tropo_m: row.sigma_tropo_m,
        });
    }
    Ok(CoreSbasErrorModel::new(out))
}

pub(crate) unsafe fn sbas_sis_error_from_c(
    fn_name: &str,
    row: &SidereonSbasSisError,
) -> Result<CoreSbasSisError, SidereonStatus> {
    Ok(CoreSbasSisError {
        id: parse_satellite_token_for_arg(fn_name, "row.sat_id", row.sat_id)?,
        sigma_flt_m: row.sigma_flt_m,
        sigma_uire_m: row.sigma_uire_m,
        sigma_air_m: row.sigma_air_m,
        sigma_tropo_m: row.sigma_tropo_m,
    })
}

unsafe fn parse_satellite_token_for_arg(
    fn_name: &str,
    arg_name: &str,
    sat_id: *const c_char,
) -> Result<GnssSatelliteId, SidereonStatus> {
    if sat_id.is_null() {
        set_last_error(format!("{fn_name}: null {arg_name}"));
        return Err(SidereonStatus::NullPointer);
    }
    let mut token_len = None;
    for idx in 0..=MAX_SATELLITE_TOKEN_BYTES {
        if *sat_id.add(idx) == 0 {
            token_len = Some(idx);
            break;
        }
    }
    let Some(token_len) = token_len else {
        set_last_error(format!(
            "{fn_name}: {arg_name} is not null-terminated within {MAX_SATELLITE_TOKEN_BYTES} bytes"
        ));
        return Err(SidereonStatus::InvalidArgument);
    };
    let bytes = slice::from_raw_parts(sat_id.cast::<u8>(), token_len);
    let token = match str::from_utf8(bytes) {
        Ok(token) => token,
        Err(_) => {
            set_last_error(format!("{fn_name}: {arg_name} is not valid UTF-8"));
            return Err(SidereonStatus::InvalidToken);
        }
    };
    GnssSatelliteId::from_str(token).map_err(|_| {
        set_last_error(format!("{fn_name}: invalid {arg_name}: {token}"));
        SidereonStatus::InvalidToken
    })
}

pub(crate) fn map_sbas_pl_error(
    fn_name: &str,
    err: CoreSbasPlError,
    out_error: &mut SidereonSbasPlError,
) -> SidereonStatus {
    set_last_error(format!("{fn_name}: {err}"));
    *out_error = match err {
        CoreSbasPlError::InsufficientGeometry => SidereonSbasPlError::InsufficientGeometry,
        CoreSbasPlError::NumericalFailure => SidereonSbasPlError::NumericalFailure,
        CoreSbasPlError::InvalidErrorModel => SidereonSbasPlError::InvalidErrorModel,
        CoreSbasPlError::Ut1OutsideCoverage(_) => SidereonSbasPlError::Ut1OutsideCoverage,
    };
    match err {
        CoreSbasPlError::InvalidErrorModel => SidereonStatus::InvalidArgument,
        CoreSbasPlError::InsufficientGeometry | CoreSbasPlError::NumericalFailure => {
            SidereonStatus::Solve
        }
        CoreSbasPlError::Ut1OutsideCoverage(_) => SidereonStatus::Ut1OutsideCoverage,
    }
}

#[cfg(test)]
mod alias_tests {
    use super::*;

    #[repr(C)]
    union GeometryProtectionStorage {
        geometry: SidereonSbasProtectionGeometry,
        protection: SidereonSbasProtection,
    }

    #[test]
    fn protection_output_may_overlap_geometry_input() {
        let geometry = SidereonSbasProtectionGeometry {
            rows: ptr::null(),
            row_count: 1,
            receiver: SidereonGeodetic {
                lat_rad: 0.0,
                lon_rad: 0.0,
                height_m: 0.0,
            },
            clock_systems: ptr::null(),
            clock_system_count: 0,
        };
        let model = SidereonSbasErrorModel {
            rows: ptr::null(),
            row_count: 0,
        };
        let mut storage = GeometryProtectionStorage { geometry };
        let storage_ptr = &mut storage as *mut GeometryProtectionStorage;
        let geometry_ptr = unsafe { ptr::addr_of!((*storage_ptr).geometry) };
        let protection_ptr = unsafe { ptr::addr_of_mut!((*storage_ptr).protection) };
        let mut error = SidereonSbasPlError::NumericalFailure;

        assert_eq!(
            unsafe {
                sidereon_sbas_protection_levels(
                    geometry_ptr,
                    &model,
                    SidereonSbasKMultipliers {
                        k_h: 6.0,
                        k_v: 5.33,
                    },
                    protection_ptr,
                    &mut error,
                )
            },
            SidereonStatus::NullPointer
        );
        assert_eq!(error, SidereonSbasPlError::None);
        let protection = unsafe { protection_ptr.read() };
        assert_eq!(protection.hpl_m, 0.0);
        assert_eq!(protection.vpl_m, 0.0);
        assert_eq!(protection.d_major_m, 0.0);
        assert_eq!(protection.sigma_u_m, 0.0);
        assert_eq!(protection.d_east_m, 0.0);
        assert_eq!(protection.d_north_m, 0.0);
        assert_eq!(protection.d_en_m2, 0.0);
    }

    #[test]
    fn valid_protection_result_matches_when_output_overlaps_geometry() {
        let receiver = SidereonGeodetic {
            lat_rad: 0.0,
            lon_rad: 0.0,
            height_m: 0.0,
        };
        let ids = [b"G01\0" as &[u8], b"G02\0", b"G03\0", b"G04\0", b"G05\0"];
        let az_el = [
            (15.0, 15.0),
            (80.0, 70.0),
            (155.0, 25.0),
            (230.0, 55.0),
            (310.0, 35.0),
        ];
        let mut rows = [SidereonSbasProtectionRow {
            sat_id: ptr::null(),
            line_of_sight: SidereonLineOfSight {
                e_x: 0.0,
                e_y: 0.0,
                e_z: 0.0,
            },
            system: SidereonGnssSystem::Gps as u32,
            elevation_rad: 0.0,
        }; 5];
        let mut errors = [SidereonSbasSisError {
            sat_id: ptr::null(),
            sigma_flt_m: 0.0,
            sigma_uire_m: 0.0,
            sigma_air_m: 0.0,
            sigma_tropo_m: 0.0,
        }; 5];
        for index in 0..5 {
            rows[index].sat_id = ids[index].as_ptr().cast();
            rows[index].elevation_rad = az_el[index].1 * std::f64::consts::PI / 180.0;
            assert_eq!(
                unsafe {
                    sidereon_line_of_sight_from_az_el_deg(
                        az_el[index].0,
                        az_el[index].1,
                        receiver,
                        &mut rows[index].line_of_sight,
                    )
                },
                SidereonStatus::Ok
            );
            errors[index] = SidereonSbasSisError {
                sat_id: ids[index].as_ptr().cast(),
                sigma_flt_m: [2.0, 1.0, 1.5, 1.2, 1.8][index],
                sigma_uire_m: 0.0,
                sigma_air_m: 0.0,
                sigma_tropo_m: 0.0,
            };
        }
        let clocks = [SidereonGnssSystem::Gps as u32];
        let geometry = SidereonSbasProtectionGeometry {
            rows: rows.as_ptr(),
            row_count: rows.len(),
            receiver,
            clock_systems: clocks.as_ptr(),
            clock_system_count: clocks.len(),
        };
        let model = SidereonSbasErrorModel {
            rows: errors.as_ptr(),
            row_count: errors.len(),
        };
        let k = SidereonSbasKMultipliers {
            k_h: 6.0,
            k_v: 5.33,
        };
        let mut expected = SidereonSbasProtection {
            hpl_m: 0.0,
            vpl_m: 0.0,
            d_major_m: 0.0,
            sigma_u_m: 0.0,
            d_east_m: 0.0,
            d_north_m: 0.0,
            d_en_m2: 0.0,
        };
        let mut expected_error = SidereonSbasPlError::None;
        assert_eq!(
            unsafe {
                sidereon_sbas_protection_levels(
                    &geometry,
                    &model,
                    k,
                    &mut expected,
                    &mut expected_error,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(expected_error, SidereonSbasPlError::None);

        // A satellite that is there twice.
        let mut twice = rows;
        twice[1].sat_id = twice[0].sat_id;
        let doubled = SidereonSbasProtectionGeometry {
            rows: twice.as_ptr(),
            ..geometry
        };
        let (mut none, mut reason) = (expected, SidereonSbasPlError::None);
        assert_ne!(
            unsafe { sidereon_sbas_protection_levels(&doubled, &model, k, &mut none, &mut reason) },
            SidereonStatus::Ok
        );
        assert_eq!(reason, SidereonSbasPlError::InsufficientGeometry);

        let mut storage = GeometryProtectionStorage { geometry };
        let storage_ptr = &mut storage as *mut GeometryProtectionStorage;
        let geometry_ptr = unsafe { ptr::addr_of!((*storage_ptr).geometry) };
        let protection_ptr = unsafe { ptr::addr_of_mut!((*storage_ptr).protection) };
        let mut actual_error = SidereonSbasPlError::None;
        assert_eq!(
            unsafe {
                sidereon_sbas_protection_levels(
                    geometry_ptr,
                    &model,
                    k,
                    protection_ptr,
                    &mut actual_error,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(actual_error, expected_error);
        let actual = unsafe { protection_ptr.read() };
        assert_eq!(actual.hpl_m, expected.hpl_m);
        assert_eq!(actual.vpl_m, expected.vpl_m);
        assert_eq!(actual.d_major_m, expected.d_major_m);
        assert_eq!(actual.sigma_u_m, expected.sigma_u_m);
        assert_eq!(actual.d_east_m, expected.d_east_m);
        assert_eq!(actual.d_north_m, expected.d_north_m);
        assert_eq!(actual.d_en_m2, expected.d_en_m2);
    }
}
