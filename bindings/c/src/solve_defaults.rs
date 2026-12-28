//! Values that the engine takes where a caller states none, coefficient sets to state
//! instead, and the ionosphere sets and models of a solve.

use super::*;
use crate::broadcast::{SidereonGalileoNequickCoeffs, SidereonKlobucharAlphaBeta};
use crate::geometry_source::write_list;
use crate::ppp::SidereonPppMeasurementWeights;
use crate::spp::{SidereonSolutionValidationOptions, SidereonSppSolution};
use sidereon_core::atmosphere::{ionosphere_delay, IonoModel, KlobucharParams};
use sidereon_core::positioning::{
    AppliedIonosphere, BroadcastIonosphere, EphemerisSource, GalileoNequickCoeffs, KlobucharArea,
    KlobucharCoeffs, NavicL1Klobuchar,
};
use sidereon_core::precise_positioning::MeasurementWeights;
use sidereon_core::quality::{validate_solution_values, SolutionValues};

/// Model that corrected the ionosphere of a system in a position solve.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonAppliedIonosphere {
    /// Klobuchar with the GPS set, scaled from L1.
    GpsKlobuchar = 0,
    /// Klobuchar with the BeiDou set, scaled from B1I.
    BeidouKlobuchar = 1,
    /// NeQuick-G with the Galileo coefficients.
    NequickG = 2,
    /// Klobuchar with the QZSS set for the wide area, scaled from L1.
    QzssWideAreaKlobuchar = 3,
    /// Klobuchar with the QZSS set for the area around Japan, scaled from L1.
    QzssJapanAreaKlobuchar = 4,
    /// Klobuchar with the NavIC set, scaled from L5.
    NavicKlobuchar = 5,
    /// The SBAS ionosphere grid.
    SbasGrid = 6,
}

/// The ionosphere model of one system in a position solution.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonSystemIonosphere {
    /// SidereonGnssSystem code.
    pub system: u32,
    /// SidereonAppliedIonosphere code.
    pub model: u32,
}

/// The area a broadcast Klobuchar set is for, by the geodetic position of the receiver. The
/// limits belong to the area.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonKlobucharArea {
    /// Least and greatest longitude, degrees.
    pub longitude_deg: [f64; 2],
    /// Least and greatest latitude, degrees.
    pub latitude_deg: [f64; 2],
}

/// The Klobuchar set of the NavIC L1 message with the area the message states for it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNavicL1Klobuchar {
    /// The set, whose delay is that on L5.
    pub coefficients: SidereonKlobucharAlphaBeta,
    /// The area of the set.
    pub area: SidereonKlobucharArea,
}

/// Broadcast ionosphere coefficients for the solves over a
/// SidereonEphemerisSourceRefV2, in place of those of its product. A set with `present`
/// false is not stated, and neither is a Klobuchar set of eight zeros.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastIonosphere {
    /// GPS set, on L1. It serves every system without a set of its own.
    pub gps: SidereonKlobucharAlphaBeta,
    /// BeiDou set, on B1I.
    pub beidou: SidereonKlobucharAlphaBeta,
    /// Galileo NeQuick-G coefficients.
    pub galileo: SidereonGalileoNequickCoeffs,
    /// QZSS set for receivers from 60 degrees south to 60 degrees north and from 90 to 180
    /// degrees east, on L1.
    pub qzss_wide_area: SidereonKlobucharAlphaBeta,
    /// QZSS set for receivers from 22 to 50 degrees north and from 110 to 160 degrees
    /// east, on L1. It comes before the one for the wide area.
    pub qzss_japan_area: SidereonKlobucharAlphaBeta,
    /// NavIC set for receivers from the equator to 40 degrees north and from 60 to 105
    /// degrees east, on L5.
    pub navic: SidereonKlobucharAlphaBeta,
    /// NavIC set of the L1 message for receivers in the area it states, on L5 too. Inside
    /// its area it comes before navic. It is not stated where coefficients.present is
    /// false; its area is not read then.
    pub navic_l1: SidereonNavicL1Klobuchar,
}

/// Default steps and tolerance for the arguments of the almanac searches.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonAlmanacSearchDefaults {
    /// Step of the searches for seasons, moon phases, eclipses and planetary events,
    /// seconds.
    pub step_seconds: f64,
    /// Step of the search for meridian transits, seconds.
    pub transit_step_seconds: f64,
    /// Tolerance of the time of an event, seconds.
    pub time_tolerance_seconds: f64,
}

/// Reference indices of NRLMSISE-00 for a quiet Sun.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonAtmosphereReferenceIndices {
    /// Daily F10.7 solar flux.
    pub f107: f64,
    /// 81-day average F10.7 solar flux.
    pub f107a: f64,
    /// Daily magnetic index Ap.
    pub ap: f64,
}

/// The values of a finished position solution that
/// sidereon_validate_solution_values checks.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSolutionValues {
    /// Receiver position, Earth-fixed, metres.
    pub position_ecef_m: [f64; 3],
    /// Residuals of the used satellites after the fit, metres.
    pub residuals_m: *const f64,
    /// Number of residuals.
    pub residual_count: usize,
    /// Whether `pdop` is stated. Without it the geometry counts as rank deficient, which
    /// is refused.
    pub has_pdop: bool,
    /// Position dilution of precision.
    pub pdop: f64,
    /// Whether `single_clock_gdop` is stated. A limit of the GDOP refuses values without
    /// it.
    pub has_single_clock_gdop: bool,
    /// Geometric dilution of precision with one receiver clock.
    pub single_clock_gdop: f64,
}

/// Broadcast model for sidereon_broadcast_ionosphere_delay_m. Exactly one of the two sets
/// is `present`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonBroadcastIonosphereModel {
    /// Klobuchar with these coefficients. Eight zeros stand for those of 2004-01-01, as in
    /// sidereon_klobuchar_native.
    pub klobuchar: SidereonKlobucharAlphaBeta,
    /// The compact Galileo model with these coefficients.
    pub galileo_nequick: SidereonGalileoNequickCoeffs,
}

fn klobuchar_to_c(set: Option<KlobucharCoeffs>) -> SidereonKlobucharAlphaBeta {
    set.map_or(
        SidereonKlobucharAlphaBeta {
            present: false,
            alpha: [0.0; 4],
            beta: [0.0; 4],
        },
        |set| SidereonKlobucharAlphaBeta {
            present: true,
            alpha: set.alpha,
            beta: set.beta,
        },
    )
}

fn nequick_to_c(coeffs: Option<GalileoNequickCoeffs>) -> SidereonGalileoNequickCoeffs {
    let present = coeffs.is_some();
    let value = coeffs.unwrap_or(GalileoNequickCoeffs {
        ai0: 0.0,
        ai1: 0.0,
        ai2: 0.0,
    });
    SidereonGalileoNequickCoeffs {
        present,
        ai0: value.ai0,
        ai1: value.ai1,
        ai2: value.ai2,
    }
}

pub(crate) fn klobuchar_area_to_c(area: KlobucharArea) -> SidereonKlobucharArea {
    SidereonKlobucharArea {
        longitude_deg: area.longitude_deg,
        latitude_deg: area.latitude_deg,
    }
}

pub(crate) fn empty_klobuchar_area() -> SidereonKlobucharArea {
    SidereonKlobucharArea {
        longitude_deg: [0.0; 2],
        latitude_deg: [0.0; 2],
    }
}

/// The area of a caller. A limit that is not finite and a least limit above the greatest
/// are refused.
fn klobuchar_area_from_c(
    fn_name: &str,
    arg_name: &str,
    area: &SidereonKlobucharArea,
) -> Result<KlobucharArea, SidereonStatus> {
    for (name, [least, greatest]) in [
        ("longitude_deg", area.longitude_deg),
        ("latitude_deg", area.latitude_deg),
    ] {
        if !(least.is_finite() && greatest.is_finite() && least <= greatest) {
            return Err(extra_invalid_arg(
                fn_name,
                format!("{arg_name}.{name} must be the least and the greatest value, finite"),
            ));
        }
    }
    Ok(KlobucharArea::new(area.longitude_deg, area.latitude_deg))
}

/// Whether a receiver is in the area of a Klobuchar set. An area with a limit that is not
/// finite or with a least limit above the greatest is refused.
///
/// Safety: area and receiver must point to their structures; out_contains must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_klobuchar_area_contains(
    area: *const SidereonKlobucharArea,
    receiver: *const SidereonGeodetic,
    out_contains: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_klobuchar_area_contains";
    clear_outputs!([out_contains], [area, receiver]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_contains, OP, "out_contains"));
        let area = c_try!(require_ref(area, OP, "area"));
        let area = c_try!(klobuchar_area_from_c(OP, "area", area));
        let receiver = c_try!(require_ref(receiver, OP, "receiver"));
        let receiver =
            c_try!(
                Wgs84Geodetic::new(receiver.lat_rad, receiver.lon_rad, receiver.height_m)
                    .map_err(|err| extra_invalid_arg(OP, format!("receiver: {err}")))
            );
        *out = area.contains(receiver);
        SidereonStatus::Ok
    })
}

fn ionosphere_to_c(sets: BroadcastIonosphere) -> SidereonBroadcastIonosphere {
    SidereonBroadcastIonosphere {
        gps: klobuchar_to_c(sets.gps),
        beidou: klobuchar_to_c(sets.beidou),
        galileo: nequick_to_c(sets.galileo),
        qzss_wide_area: klobuchar_to_c(sets.qzss_wide_area),
        qzss_japan_area: klobuchar_to_c(sets.qzss_japan_area),
        navic: klobuchar_to_c(sets.navic),
        navic_l1: SidereonNavicL1Klobuchar {
            coefficients: klobuchar_to_c(sets.navic_l1.map(|set| set.coefficients)),
            area: sets
                .navic_l1
                .map_or_else(empty_klobuchar_area, |set| klobuchar_area_to_c(set.area)),
        },
    }
}

/// The sets of a caller. A set with a coefficient that is not finite, and a structure
/// that states no set, are refused.
pub(crate) fn ionosphere_from_c(
    fn_name: &str,
    sets: &SidereonBroadcastIonosphere,
) -> Result<BroadcastIonosphere, SidereonStatus> {
    let set = |name: &str, set: &SidereonKlobucharAlphaBeta| {
        if !set.present {
            return Ok(None);
        }
        if !set.alpha.iter().chain(&set.beta).all(|v| v.is_finite()) {
            return Err(extra_invalid_arg(
                fn_name,
                format!("source.ionosphere.{name} must be finite"),
            ));
        }
        let coeffs = KlobucharCoeffs {
            alpha: set.alpha,
            beta: set.beta,
        };
        Ok((coeffs != KlobucharCoeffs::UNSTATED).then_some(coeffs))
    };
    let mut out = BroadcastIonosphere::default();
    out.gps = set("gps", &sets.gps)?;
    out.beidou = set("beidou", &sets.beidou)?;
    out.qzss_wide_area = set("qzss_wide_area", &sets.qzss_wide_area)?;
    out.qzss_japan_area = set("qzss_japan_area", &sets.qzss_japan_area)?;
    out.navic = set("navic", &sets.navic)?;
    if let Some(coefficients) = set("navic_l1.coefficients", &sets.navic_l1.coefficients)? {
        let area = klobuchar_area_from_c(
            fn_name,
            "source.ionosphere.navic_l1.area",
            &sets.navic_l1.area,
        )?;
        out.navic_l1 = Some(NavicL1Klobuchar::new(coefficients, area));
    }
    out.galileo = crate::spp::galileo_nequick_from_c(&sets.galileo);
    if out == BroadcastIonosphere::default() {
        return Err(extra_invalid_arg(
            fn_name,
            "source.ionosphere states no set; pass NULL to leave it out",
        ));
    }
    Ok(out)
}

/// Read the sets that a solve over a source takes at an instant, GPS time in seconds
/// past J2000: those of the navigation product, or those stated in the reference. A
/// source without a product states none.
///
/// Safety: source must point to a live reference; out must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ionosphere_at(
    source: *const SidereonEphemerisSourceRef,
    t_gpst_j2000_s: f64,
    out: *mut SidereonBroadcastIonosphere,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ionosphere_at";
    clear_outputs!([out], [source], [crate::source_ranges(source)]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = ionosphere_to_c(BroadcastIonosphere::default());
        c_try!(crate::broadcast_records::require_finite_time(
            OP,
            "t_gpst_j2000_s",
            t_gpst_j2000_s
        ));
        let sets = c_try!(crate::ephemeris_source::with_ephemeris_source(
            OP,
            source,
            |source| {
                EphemerisSource::broadcast_ionosphere_at_gpst_j2000_s(source, t_gpst_j2000_s)
            }
        ));
        *out = ionosphere_to_c(sets);
        SidereonStatus::Ok
    })
}

/// Copy the ionosphere model of every used system of a position solution, in the order of
/// the used satellites. The list is empty where the solve did not correct the ionosphere.
///
/// Safety: solution must be a live handle; out must point to len entries, or be NULL
/// with len 0 for a size query; out_written and out_required must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_ionosphere_models(
    solution: *const SidereonSppSolution,
    out: *mut SidereonSystemIonosphere,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_spp_solution_ionosphere_models";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let solution = c_try!(require_ref(solution, OP, "solution"));
        let mut rows = Vec::with_capacity(solution.inner.ionosphere_models.len());
        for (system, model) in &solution.inner.ionosphere_models {
            let model = match model {
                AppliedIonosphere::GpsKlobuchar => SidereonAppliedIonosphere::GpsKlobuchar,
                AppliedIonosphere::BeidouKlobuchar => SidereonAppliedIonosphere::BeidouKlobuchar,
                AppliedIonosphere::NequickG => SidereonAppliedIonosphere::NequickG,
                AppliedIonosphere::QzssWideAreaKlobuchar => {
                    SidereonAppliedIonosphere::QzssWideAreaKlobuchar
                }
                AppliedIonosphere::QzssJapanAreaKlobuchar => {
                    SidereonAppliedIonosphere::QzssJapanAreaKlobuchar
                }
                AppliedIonosphere::NavicKlobuchar => SidereonAppliedIonosphere::NavicKlobuchar,
                AppliedIonosphere::SbasGrid => SidereonAppliedIonosphere::SbasGrid,
                other => {
                    return extra_invalid_arg(
                        OP,
                        format!("the ionosphere model {other:?} has no code"),
                    )
                }
            };
            rows.push(SidereonSystemIonosphere {
                system: gnss_system_to_c(*system) as u32,
                model: model as u32,
            });
        }
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Write the GPS Klobuchar coefficients of 2004-01-01, which RTKLIB takes where it has no
/// set. They are an average ionosphere and not that of the day. A solve takes them only
/// where they are stated.
///
/// Safety: out must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_klobuchar_gps_2004_01_01(
    out: *mut SidereonKlobucharAlphaBeta,
) -> SidereonStatus {
    const OP: &str = "sidereon_klobuchar_gps_2004_01_01";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out"))
            .write(klobuchar_to_c(Some(KlobucharCoeffs::GPS_2004_01_01)));
        SidereonStatus::Ok
    })
}

/// Write the value for `galileo_nequick` that states the GPS Klobuchar set for Galileo,
/// whatever the navigation product has. Pass it on as it is: its coefficients are a
/// marker and not a model.
///
/// Safety: out must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_galileo_nequick_use_gps_klobuchar(
    out: *mut SidereonGalileoNequickCoeffs,
) -> SidereonStatus {
    const OP: &str = "sidereon_galileo_nequick_use_gps_klobuchar";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out"))
            .write(nequick_to_c(Some(GalileoNequickCoeffs::USE_GPS_KLOBUCHAR)));
        SidereonStatus::Ok
    })
}

/// Write the ionosphere delay of a signal under a broadcast model, metres.
///
/// The Klobuchar model converts the epoch to GPS time and the Galileo model to Galileo
/// System Time, so that one instant has one delay in every time scale. State the epoch in
/// the scale it is in, and do not convert it before.
///
/// Safety: receiver, epoch and model must point to their structures; out_delay_m must be
/// writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_ionosphere_delay_m(
    receiver: *const SidereonGeodetic,
    elevation_rad: f64,
    azimuth_rad: f64,
    epoch: *const crate::rinex_clock::SidereonClockEpoch,
    frequency_hz: f64,
    model: *const SidereonBroadcastIonosphereModel,
    out_delay_m: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_ionosphere_delay_m";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_delay_m, OP, "out_delay_m"));
        *out = 0.0;
        let receiver = c_try!(require_ref(receiver, OP, "receiver"));
        let epoch = c_try!(require_ref(epoch, OP, "epoch"));
        let model = c_try!(require_ref(model, OP, "model"));
        let receiver =
            match Wgs84Geodetic::new(receiver.lat_rad, receiver.lon_rad, receiver.height_m) {
                Ok(receiver) => receiver,
                Err(err) => return extra_invalid_arg(OP, format!("receiver: {err}")),
            };
        let epoch = c_try!(crate::rinex_clock::clock_epoch_from_c(OP, "epoch", epoch));
        let model = match (model.klobuchar.present, model.galileo_nequick.present) {
            (true, false) => IonoModel::Klobuchar(KlobucharParams {
                alpha: model.klobuchar.alpha,
                beta: model.klobuchar.beta,
            }),
            (false, true) => IonoModel::GalileoNequickG(GalileoNequickCoeffs {
                ai0: model.galileo_nequick.ai0,
                ai1: model.galileo_nequick.ai1,
                ai2: model.galileo_nequick.ai2,
            }),
            _ => return extra_invalid_arg(OP, "model states not exactly one set"),
        };
        match ionosphere_delay(
            receiver,
            elevation_rad,
            azimuth_rad,
            epoch,
            frequency_hz,
            &model,
        ) {
            Ok(delay) => {
                *out = delay;
                SidereonStatus::Ok
            }
            Err(err) => extra_invalid_arg(OP, err.to_string()),
        }
    })
}

/// Apply the plausibility checks of sidereon_validate_receiver_solution to the values of a
/// solution whose handle is no longer there. The status and the error are the same.
///
/// Safety: values must point to a SidereonSolutionValues with residual_count residuals;
/// options must point to a SidereonSolutionValidationOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_validate_solution_values(
    values: *const SidereonSolutionValues,
    options: *const SidereonSolutionValidationOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_validate_solution_values";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let values = c_try!(require_ref(values, OP, "values"));
        let options = c_try!(require_ref(options, OP, "options"));
        let residuals = c_try!(require_slice(
            values.residuals_m,
            values.residual_count,
            OP,
            "values.residuals_m"
        ));
        let core = SolutionValues::new(
            values.position_ecef_m,
            residuals,
            values.has_pdop.then_some(values.pdop),
        )
        .with_single_clock_gdop(
            values
                .has_single_clock_gdop
                .then_some(values.single_clock_gdop),
        );
        crate::spp::solution_validation_status(
            OP,
            validate_solution_values(
                &core,
                crate::spp::solution_validation_options_from_c(options),
            ),
        )
    })
}

/// Write the weights for code and phase noise stated as standard deviations in metres. A
/// weight is the inverse of the standard deviation; one that is not finite and positive is
/// refused.
///
/// Safety: out must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_measurement_weights_from_sigmas(
    code_sigma_m: f64,
    phase_sigma_m: f64,
    elevation_weighting: bool,
    out: *mut SidereonPppMeasurementWeights,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_measurement_weights_from_sigmas";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        *out = SidereonPppMeasurementWeights {
            code: 0.0,
            phase: 0.0,
            elevation_weighting: false,
        };
        match MeasurementWeights::from_sigmas(code_sigma_m, phase_sigma_m, elevation_weighting) {
            Ok(weights) => {
                *out = SidereonPppMeasurementWeights {
                    code: weights.code,
                    phase: weights.phase,
                    elevation_weighting: weights.elevation_weighting,
                };
                SidereonStatus::Ok
            }
            Err(error) => crate::solve::map_ppp_float_core_error(OP, &error),
        }
    })
}

/// The default steps and tolerance for the arguments of the almanac searches.
#[no_mangle]
pub extern "C" fn sidereon_almanac_search_defaults() -> SidereonAlmanacSearchDefaults {
    use sidereon_core::astro::almanac as core;
    SidereonAlmanacSearchDefaults {
        step_seconds: core::DEFAULT_STEP_SECONDS,
        transit_step_seconds: core::DEFAULT_TRANSIT_STEP_SECONDS,
        time_tolerance_seconds: core::DEFAULT_TIME_TOLERANCE_SECONDS,
    }
}

/// The reference indices of NRLMSISE-00 for a quiet Sun, for a caller who has no indices
/// of the day. The density depends on them by factors.
#[no_mangle]
pub extern "C" fn sidereon_atmosphere_reference_indices() -> SidereonAtmosphereReferenceIndices {
    SidereonAtmosphereReferenceIndices {
        f107: DEFAULT_F107,
        f107a: DEFAULT_F107A,
        ap: DEFAULT_AP,
    }
}

/// The range in kilometres that standard magnitudes of satellites refer to: the usual
/// `reference_range_km` of sidereon_satellite_visual_magnitude.
#[no_mangle]
pub extern "C" fn sidereon_standard_magnitude_range_km() -> f64 {
    sidereon_core::astro::observation::STANDARD_MAGNITUDE_RANGE_KM
}

/// The version of a new OEM, as a null-terminated text that is never released.
#[no_mangle]
pub extern "C" fn sidereon_oem_default_version() -> *const c_char {
    static_text(&OEM_VERSION, sidereon_core::astro::oem::DEFAULT_OEM_VERSION)
}

/// The version of a new OPM, as a null-terminated text that is never released.
#[no_mangle]
pub extern "C" fn sidereon_opm_default_version() -> *const c_char {
    static_text(&OPM_VERSION, sidereon_core::astro::opm::DEFAULT_OPM_VERSION)
}

/// The version of a new TDM, as a null-terminated text that is never released.
#[no_mangle]
pub extern "C" fn sidereon_tdm_default_version() -> *const c_char {
    static_text(&TDM_VERSION, sidereon_core::astro::tdm::DEFAULT_TDM_VERSION)
}

type StaticText = std::sync::OnceLock<std::ffi::CString>;
static OEM_VERSION: StaticText = StaticText::new();
static OPM_VERSION: StaticText = StaticText::new();
static TDM_VERSION: StaticText = StaticText::new();

fn static_text(cell: &'static StaticText, text: &str) -> *const c_char {
    cell.get_or_init(|| std::ffi::CString::new(text).unwrap_or_default())
        .as_ptr()
}
