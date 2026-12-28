use super::*;
use crate::geometry_source::write_list;

/// The result of a PPP float solve. Opaque to C. Create with
/// sidereon_solve_ppp_float and release with sidereon_ppp_float_solution_free.
pub struct SidereonPppFloatSolution {
    pub(crate) inner: PppFloatSolutionInner,
}

/// The result of a PPP fixed solve. Opaque to C. Create with
/// sidereon_solve_ppp_fixed and release with sidereon_ppp_fixed_solution_free.
pub struct SidereonPppFixedSolution {
    pub(crate) inner: PppFixedSolutionInner,
}

/// Owned ambiguity-search metadata extracted from a fixed PPP solution. Create
/// with sidereon_ppp_fixed_solution_ambiguity_search and release with
/// sidereon_ppp_ambiguity_search_free.
pub struct SidereonPppAmbiguitySearch {
    inner: sidereon_core::precise_positioning::AmbiguitySearch,
}

unsafe fn ppp_reject_equal_overlap<L, R>(
    fn_name: &str,
    left: *const L,
    right: *const R,
    out_equal: *mut bool,
) -> Result<(), SidereonStatus> {
    reject_output_overlaps_handle(fn_name, out_equal, "out_equal", left, "left")?;
    reject_output_overlaps_handle(fn_name, out_equal, "out_equal", right, "right")?;
    Ok(())
}

unsafe fn ppp_reject_copy_outputs_overlap_handle<H, O>(
    fn_name: &str,
    handle: *const H,
    handle_name: &str,
    out: *mut O,
    out_written: *mut usize,
    out_required: *mut usize,
) -> Result<(), SidereonStatus> {
    reject_output_overlaps_handle(fn_name, out, "out", handle, handle_name)?;
    reject_output_overlaps_handle(fn_name, out_written, "out_written", handle, handle_name)?;
    reject_output_overlaps_handle(fn_name, out_required, "out_required", handle, handle_name)?;
    Ok(())
}

/// Fixed-size null-terminated PPP ambiguity id storage. Values returned by
/// Sidereon are always null-terminated.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppId {
    /// Null-terminated id bytes.
    pub bytes: [c_char; 65],
}

/// Terminal status of a PPP float or fixed least-squares solve.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppSolveStatus {
    /// State update tolerances were reached.
    StateTolerance = 0,
    /// Maximum iterations were reached.
    MaxIterations = 1,
}

/// Integer ambiguity-fix verdict for a PPP fixed solve.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppIntegerStatus {
    /// The ambiguity search accepted an integer fix.
    Fixed = 0,
    /// The ambiguity search rejected the integer fix.
    NotFixed = 1,
}

/// Civil timestamp for one PPP epoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppCivilDateTime {
    /// Calendar year.
    pub year: i32,
    /// Calendar month, 1 through 12.
    pub month: u8,
    /// Calendar day, 1 through 31.
    pub day: u8,
    /// Hour of day.
    pub hour: u8,
    /// Minute of hour.
    pub minute: u8,
    /// Seconds of minute.
    pub second: f64,
}

/// One ionosphere-free code/phase observation in a PPP epoch.
#[repr(C)]
pub struct SidereonPppObservation {
    /// Null-terminated satellite token, for example G08.
    pub sat_id: *const c_char,
    /// Null-terminated ambiguity id. Split arcs may use ids like G08#2.
    pub ambiguity_id: *const c_char,
    /// Ionosphere-free code observable in meters.
    pub code_m: f64,
    /// Ionosphere-free carrier phase observable in meters.
    pub phase_m: f64,
    /// First raw carrier frequency in Hz, or 0 when not supplied.
    pub freq1_hz: f64,
    /// Second raw carrier frequency in Hz, or 0 when not supplied.
    pub freq2_hz: f64,
    /// Tracking code of the first pseudorange as a null-terminated RINEX 3
    /// band and attribute ("1C") or observation code ("C1C"), in the RINEX
    /// 3.04 convention. The four signal fields are all NULL, which leaves the
    /// observation's signals unstated, or all set. An SSR/HAS bias applies
    /// only to an observation formed from the bias's exact signal, so an
    /// observation with unstated signals receives none.
    pub code1_signal: *const c_char,
    /// Tracking code of the second pseudorange, as code1_signal.
    pub code2_signal: *const c_char,
    /// Tracking code of the first carrier phase, as code1_signal.
    pub phase1_signal: *const c_char,
    /// Tracking code of the second carrier phase, as code1_signal.
    pub phase2_signal: *const c_char,
    /// Whether `glonass_channel` is set.
    pub has_glonass_channel: bool,
    /// GLONASS FDMA frequency channel of the satellite, which resolves its
    /// carriers where the frequencies are not given.
    pub glonass_channel: i8,
}

/// One static PPP epoch. `civil`, the split Julian date and `t_rx_j2000_s` state one
/// instant, within 1e-4 s; the first two can also be in another time scale of
/// observation files (GPS time, UTC, BeiDou time or TAI). An epoch whose parts state
/// different instants is refused.
///
/// An epoch has one observation of a satellite, or one of each of its signals. Two signals
/// of a satellite have ambiguity ids of their own and different signal fields or carrier
/// frequencies. The solves refuse any other repetition: the float and fixed solves and the
/// fault exclusion with SIDEREON_STATUS_SOLVE and the ambiguity id of the later observation,
/// the kinematic solve with SIDEREON_STATUS_INVALID_ARGUMENT.
#[repr(C)]
pub struct SidereonPppEpoch {
    /// Civil timestamp used by the PPP correction model.
    pub civil: SidereonPppCivilDateTime,
    /// Julian date whole-day part.
    pub jd_whole: f64,
    /// Julian date fractional-day part.
    pub jd_fraction: f64,
    /// Receive time as J2000 seconds.
    pub t_rx_j2000_s: f64,
    /// Pointer to observation_count observations.
    pub observations: *const SidereonPppObservation,
    /// Number of observations in this epoch.
    pub observation_count: usize,
}

/// One PPP string-to-f64 map entry, used for ambiguity, wavelength, and offset
/// maps.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppFloatMapEntry {
    /// Null-terminated ambiguity id.
    pub id: *const c_char,
    /// Map value.
    pub value: f64,
}

/// Initial static-arc PPP state.
#[repr(C)]
pub struct SidereonPppFloatState {
    /// Initial receiver ECEF position in meters.
    pub position_m: [f64; 3],
    /// Pointer to clock_count receiver-clock values in meters.
    pub clocks_m: *const f64,
    /// Number of receiver-clock values. Must equal epoch_count.
    pub clock_count: usize,
    /// Pointer to ambiguity_count float ambiguity entries in meters.
    pub ambiguities_m: *const SidereonPppFloatMapEntry,
    /// Number of float ambiguity entries.
    pub ambiguity_count: usize,
    /// Initial zenith troposphere residual in meters.
    pub ztd_m: f64,
    /// Initial north horizontal troposphere gradient state in meters.
    pub tropo_gradient_north_m: f64,
    /// Initial east horizontal troposphere gradient state in meters.
    pub tropo_gradient_east_m: f64,
}

/// PPP measurement weights. Values are inverse sigmas matching the engine.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppMeasurementWeights {
    /// Code inverse sigma.
    pub code: f64,
    /// Carrier phase inverse sigma.
    pub phase: f64,
    /// Whether to use elevation weighting.
    pub elevation_weighting: bool,
}

/// Maximum number of VMF1 site-wise samples carried in
/// SidereonPppTroposphereOptions.vmf_samples. Mirrors the engine
/// VMF_SITE_MAX_SAMPLES (kept a literal so cbindgen emits a usable array bound;
/// the static assertion below guarantees it tracks the engine constant).
pub const SIDEREON_PPP_VMF_SITE_MAX_SAMPLES: usize = 8;

const _: [(); SIDEREON_PPP_VMF_SITE_MAX_SAMPLES] =
    [(); sidereon_core::precise_positioning::VMF_SITE_MAX_SAMPLES];

/// Maximum distance in days for clamping a single VMF site sample. Mirrors the
/// engine's VMF_SITE_SINGLE_SAMPLE_CLAMP_DAYS exactly.
pub const SIDEREON_PPP_VMF_SITE_SINGLE_SAMPLE_CLAMP_DAYS: f64 = 0.25;

const _: () = assert!(
    SIDEREON_PPP_VMF_SITE_SINGLE_SAMPLE_CLAMP_DAYS.to_bits()
        == sidereon_core::precise_positioning::VMF_SITE_SINGLE_SAMPLE_CLAMP_DAYS.to_bits()
);

/// Tropospheric mapping-function selection for a PPP solve. Pass as a uint32_t
/// in SidereonPppTroposphereOptions.mapping.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppTropoMapping {
    /// Niell (1996) climatological mapping; needs no external data. vmf_samples
    /// is ignored.
    Niell = 0,
    /// VMF1 site-wise mapping driven by the vmf_samples a-coefficient series.
    Vmf1 = 1,
}

/// One VMF1 site-wise sample: the a coefficients at a single epoch. Used only
/// when SidereonPppTroposphereOptions.mapping is SIDEREON_PPP_TROPO_MAPPING_VMF1.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppVmfSiteSample {
    /// Modified Julian date of the sample (VMF nodes are 00/06/12/18 UT).
    pub mjd: f64,
    /// Hydrostatic a coefficient from the VMF data product.
    pub ah: f64,
    /// Wet a coefficient from the VMF data product.
    pub aw: f64,
}

/// PPP troposphere controls.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppTroposphereOptions {
    /// Enable troposphere correction.
    pub enabled: bool,
    /// Estimate zenith troposphere residual as a state component. Refused, like
    /// the gradients, when enabled is false.
    pub estimate_ztd: bool,
    /// Estimate north/east horizontal troposphere gradient states.
    pub estimate_tropo_gradients: bool,
    /// Surface pressure at the receiver in hPa. Pressure, temperature and humidity all
    /// 0, as the init functions write them, mean that no weather is stated: the solve
    /// takes the standard atmosphere at the receiver's height with a relative humidity
    /// of 0.5. Other values apply as they are.
    pub pressure_hpa: f64,
    /// Surface temperature in kelvin.
    pub temperature_k: f64,
    /// Relative humidity, 0 to 1.
    pub relative_humidity: f64,
    /// Mapping function, a SidereonPppTropoMapping value.
    pub mapping: u32,
    /// Number of valid entries in vmf_samples (1..=SIDEREON_PPP_VMF_SITE_MAX_SAMPLES);
    /// used only when mapping is VMF1. Samples must be strictly increasing in mjd
    /// with positive, finite a coefficients.
    pub vmf_sample_count: usize,
    /// VMF1 site-wise a-coefficient series, ascending in mjd.
    pub vmf_samples: [SidereonPppVmfSiteSample; SIDEREON_PPP_VMF_SITE_MAX_SAMPLES],
}

/// PPP iteration and convergence controls.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppFloatOptions {
    /// Maximum solver iterations.
    pub max_iterations: usize,
    /// Position update tolerance in meters.
    pub position_tolerance_m: f64,
    /// Clock update tolerance in meters.
    pub clock_tolerance_m: f64,
    /// Ambiguity update tolerance in meters.
    pub ambiguity_tolerance_m: f64,
    /// Zenith troposphere update tolerance in meters. A stated value is refused
    /// where the zenith delay is not estimated.
    pub ztd_tolerance_m: f64,
}

/// PPP receiver-antenna correction options for the ionosphere-free frequency
/// pair. Set SidereonPppRangeCorrections.receiver_antenna to NULL to disable.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppReceiverAntennaOptions {
    /// Null-terminated label for the first frequency calibration.
    pub freq1_label: *const c_char,
    /// First carrier frequency in Hz.
    pub freq1_hz: f64,
    /// First frequency receiver-antenna calibration.
    pub freq1: SidereonReceiverAntennaCalibration,
    /// Null-terminated label for the second frequency calibration.
    pub freq2_label: *const c_char,
    /// Second carrier frequency in Hz.
    pub freq2_hz: f64,
    /// Second frequency receiver-antenna calibration.
    pub freq2: SidereonReceiverAntennaCalibration,
}

/// One precise satellite-clock sample. Values are keyed by satellite and GPS
/// seconds, and the clock value is seconds.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppSatelliteClockRecord {
    /// Null-terminated satellite token, for example G08.
    pub sat_id: *const c_char,
    /// GPS seconds for this clock sample.
    pub gps_seconds: f64,
    /// Satellite clock value in seconds.
    pub clock_s: f64,
}

/// PPP range-correction controls. Tractable corrections are applied directly:
/// receiver_antenna, sat_clock_relativity, and satellite_clock_records. Tide,
/// phase windup, and satellite ANTEX corrections require precomputed tables, a
/// SidereonPppCorrectionLookup given to the solve; setting those flags returns
/// SIDEREON_STATUS_INVALID_ARGUMENT rather than silently ignoring them.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppRangeCorrections {
    /// Optional receiver-antenna options, or NULL to disable.
    pub receiver_antenna: *const SidereonPppReceiverAntennaOptions,
    /// Enable relativistic satellite-clock correction.
    pub sat_clock_relativity: bool,
    /// Pointer to satellite_clock_record_count satellite-clock samples.
    pub satellite_clock_records: *const SidereonPppSatelliteClockRecord,
    /// Number of satellite-clock samples.
    pub satellite_clock_record_count: usize,
    /// Unsupported in this C ABI; true returns InvalidArgument.
    pub solid_earth_tide: bool,
    /// Unsupported in this C ABI; true returns InvalidArgument.
    pub phase_windup: bool,
    /// Unsupported in this C ABI; true returns InvalidArgument.
    pub satellite_antenna: bool,
}

/// Complete typed input bundle for a PPP float solve.
#[repr(C)]
pub struct SidereonPppFloatConfig {
    /// Pointer to epoch_count epochs.
    pub epochs: *const SidereonPppEpoch,
    /// Number of epochs.
    pub epoch_count: usize,
    /// Initial PPP state.
    pub initial_state: SidereonPppFloatState,
    /// Measurement weights.
    pub weights: SidereonPppMeasurementWeights,
    /// Troposphere controls.
    pub tropo: SidereonPppTroposphereOptions,
    /// Range-correction controls.
    pub corrections: SidereonPppRangeCorrections,
    /// Float solve options.
    pub options: SidereonPppFloatOptions,
    /// Whether elevation_cutoff_deg is present.
    pub has_elevation_cutoff_deg: bool,
    /// Optional PPP observation elevation cutoff in degrees.
    pub elevation_cutoff_deg: f64,
    /// Enable residual screening.
    pub residual_screen: bool,
}

/// Additive PPP float configuration carrying fields introduced after the 3.0.6
/// caller-allocated layout. `legacy` is read in full; the additional flag is
/// passed to the engine without changing SidereonPppFloatConfig.
#[repr(C)]
pub struct SidereonPppFloatConfigV2 {
    /// Released PPP float configuration.
    pub legacy: SidereonPppFloatConfig,
    /// Estimate one residual-ionosphere state per ambiguity arc. The states of
    /// arcs connected by common epochs sum to zero: a value common to them cannot be told
    /// from the clocks and stays in them. An arc whose satellite motion does not determine
    /// the position is refused as singular. Fixed solves refuse the option.
    pub estimate_residual_ionosphere: bool,
}

/// Integer ambiguity controls for PPP fixed solving.
#[repr(C)]
pub struct SidereonPppFixedAmbiguityOptions {
    /// Pointer to wavelength_count ambiguity wavelength entries.
    pub wavelengths_m: *const SidereonPppFloatMapEntry,
    /// Number of wavelength entries.
    pub wavelength_count: usize,
    /// Pointer to offset_count ambiguity offset entries.
    pub offsets_m: *const SidereonPppFloatMapEntry,
    /// Number of offset entries.
    pub offset_count: usize,
    /// Integer ratio-test threshold.
    pub ratio_threshold: f64,
}

/// Complete typed input bundle for a PPP fixed solve.
#[repr(C)]
pub struct SidereonPppFixedConfig {
    /// Pointer to epoch_count epochs.
    pub epochs: *const SidereonPppEpoch,
    /// Number of epochs.
    pub epoch_count: usize,
    /// Measurement weights.
    pub weights: SidereonPppMeasurementWeights,
    /// Troposphere controls.
    pub tropo: SidereonPppTroposphereOptions,
    /// Range-correction controls.
    pub corrections: SidereonPppRangeCorrections,
    /// Fixed re-solve options.
    pub options: SidereonPppFloatOptions,
    /// Whether elevation_cutoff_deg is present.
    pub has_elevation_cutoff_deg: bool,
    /// Optional PPP observation elevation cutoff in degrees.
    pub elevation_cutoff_deg: f64,
    /// Integer ambiguity controls.
    pub ambiguity: SidereonPppFixedAmbiguityOptions,
}

/// Additive PPP fixed configuration carrying fields introduced after the 3.0.6
/// caller-allocated layout.
#[repr(C)]
pub struct SidereonPppFixedConfigV2 {
    /// Released PPP fixed configuration.
    pub legacy: SidereonPppFixedConfig,
    /// Residual-ionosphere states in the re-solve. The fixed solves refuse true, and a
    /// float solution that estimated the states, with SIDEREON_STATUS_INVALID_ARGUMENT:
    /// the states cannot be told from the ambiguities.
    pub estimate_residual_ionosphere: bool,
}

/// PPP position covariance outputs for static PPP solutions.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppPositionCovariances {
    /// Posterior position covariance, scaled by the residual variance factor.
    pub posterior: SidereonPositionCovariance,
    /// Unit-variance formal position covariance.
    pub formal: SidereonPositionCovariance,
    /// Conservative covariance with temporal-correlation inflation applied.
    pub temporal: SidereonPositionCovariance,
    /// Posterior scale factor.
    pub posterior_scale_factor: f64,
    /// Temporal covariance scale factor.
    pub temporal_scale_factor: f64,
}

/// Residual temporal-correlation summary used by PPP covariance inflation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppTemporalCorrelation {
    /// Whether lag1_autocorrelation is present.
    pub has_lag1_autocorrelation: bool,
    /// Lag-1 residual autocorrelation when present.
    pub lag1_autocorrelation: f64,
    /// Whether decorrelation_time_s is present.
    pub has_decorrelation_time_s: bool,
    /// Estimated residual decorrelation time in seconds when present.
    pub decorrelation_time_s: f64,
    /// Number of residual samples in the estimate.
    pub nominal_sample_count: usize,
    /// Effective independent sample count after AR(1) deflation.
    pub effective_sample_count: f64,
    /// Multiplier applied to covariance for temporal correlation.
    pub variance_inflation_factor: f64,
    /// Number of satellite and observable arcs used in the pooled estimate.
    pub arcs_used: usize,
}

/// PPP north/east troposphere gradient output.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppTropoGradientEstimate {
    /// Whether north_m/east_m are present.
    pub has_gradient: bool,
    /// North horizontal gradient in meters.
    pub north_m: f64,
    /// East horizontal gradient in meters.
    pub east_m: f64,
    /// Whether covariance_m2 is present.
    pub has_covariance_m2: bool,
    /// Posterior north/east covariance in row-major order, square meters.
    pub covariance_m2: [f64; 4],
    /// Whether formal_covariance_m2 is present.
    pub has_formal_covariance_m2: bool,
    /// Unit-variance north/east covariance in row-major order, square meters.
    pub formal_covariance_m2: [f64; 4],
}

/// One PPP float ambiguity estimate in meters.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppAmbiguity {
    /// Ambiguity id.
    pub id: SidereonPppId,
    /// Ambiguity estimate in meters.
    pub value_m: f64,
}

/// One PPP residual row, including the exact inverse-sigma weights used by the
/// engine. This is plain C value data and therefore compares field by field.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppFloatResidual {
    /// Zero-based input epoch index.
    pub epoch_index: usize,
    /// Satellite identifier.
    pub satellite_id: SidereonPppId,
    /// Ambiguity-state identifier.
    pub ambiguity_id: SidereonPppId,
    /// Code prefit residual, in meters.
    pub code_m: f64,
    /// Phase prefit residual, in meters.
    pub phase_m: f64,
    /// Code inverse-sigma row weight.
    pub code_weight: f64,
    /// Phase inverse-sigma row weight.
    pub phase_weight: f64,
}

/// One estimated residual-ionosphere state keyed by ambiguity arc. The states of arcs
/// connected by common epochs sum to zero.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppResidualIonosphere {
    /// Ambiguity-state identifier.
    pub ambiguity_id: SidereonPppId,
    /// Estimated residual ionosphere, in meters.
    pub value_m: f64,
}

/// One PPP fixed integer ambiguity estimate.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppFixedAmbiguity {
    /// Ambiguity id.
    pub id: SidereonPppId,
    /// Fixed ambiguity in carrier cycles.
    pub cycles: i64,
    /// Fixed ambiguity in meters after wavelength and offset scaling.
    pub value_m: f64,
}

/// One float ambiguity value in carrier cycles, in lattice-search order.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppFloatAmbiguityCycles {
    /// Ambiguity identifier.
    pub id: SidereonPppId,
    /// Float ambiguity in carrier cycles.
    pub value_cycles: f64,
}

/// Summary scalars for a PPP float solution.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppFloatMetadata {
    /// Solver iterations.
    pub iterations: usize,
    /// Whether the solver converged.
    pub converged: bool,
    /// Terminal solve status.
    pub status: SidereonPppSolveStatus,
    /// Whether ztd_residual_m is present.
    pub has_ztd_residual_m: bool,
    /// Zenith troposphere residual in meters when present.
    pub ztd_residual_m: f64,
    /// Code residual RMS in meters.
    pub code_rms_m: f64,
    /// Carrier phase residual RMS in meters.
    pub phase_rms_m: f64,
    /// Weighted residual RMS in meters.
    pub weighted_rms_m: f64,
    /// Number of float ambiguity estimates.
    pub ambiguity_count: usize,
    /// Number of residual rows.
    pub residual_count: usize,
    /// Number of used satellite or ambiguity ids.
    pub used_sat_count: usize,
    /// Number of solved epochs (sidereon_ppp_float_solution_solved_epochs).
    /// An input epoch left with no observations is not solved.
    pub solved_epoch_count: usize,
    /// Number of observations left out because an SSR/HAS bias they require
    /// was not resolved (sidereon_ppp_float_solution_ssr_bias_exclusions).
    pub ssr_bias_exclusion_count: usize,
    /// Number of observations left out before the solve because no
    /// transmission epoch can be placed from them
    /// (sidereon_ppp_float_solution_unplaced_observations).
    pub unplaced_observation_count: usize,
    /// Whether the solve ran the residual screen.
    pub residual_screen: bool,
    /// Number of observations the residual screen removed
    /// (sidereon_ppp_float_solution_residual_screen_removals).
    pub residual_screen_removal_count: usize,
    /// The iteration and convergence options the solve ran with.
    pub solve_options: SidereonPppFloatOptions,
}

/// Why a PPP observation places no transmission epoch. Mirrors
/// sidereon_core::precise_positioning::UnplacedObservationReason.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppUnplacedObservationReason {
    /// The code is zero or negative. RTKLIB reads a zero pseudorange as none
    /// and places no satellite for it (`satposs`); a negative code places the
    /// satellite at no meaningful epoch.
    CodeNotPositive = 0,
    /// A reason a later engine adds that this binding has no code for yet;
    /// unknown_variant names it.
    Unknown = 999,
    /// Strict SSR size policy refused an orbit/clock correction; use the V2
    /// record to read its magnitudes.
    SsrCorrectionExceedsLimit = 1,
}

/// An observation left out of a PPP solve before it solves because no
/// transmission epoch can be placed from it.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppUnplacedObservation {
    /// Zero-based index of the observation's epoch in the solve's input
    /// epochs.
    pub epoch_index: usize,
    /// Satellite id of the observation.
    pub satellite_id: SidereonPppId,
    /// Ambiguity id of the observation.
    pub ambiguity_id: SidereonPppId,
    /// Why no transmission epoch can be placed from it.
    pub reason: SidereonPppUnplacedObservationReason,
    /// The engine's name for the reason when `reason` is UNKNOWN; empty
    /// otherwise.
    pub unknown_variant: [c_char; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
}

/// Unplaced observation with optional strict-SSR refusal magnitudes.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppUnplacedObservationV2 {
    /// Zero-based input epoch index.
    pub epoch_index: usize,
    /// Satellite identifier.
    pub satellite_id: SidereonPppId,
    /// Ambiguity-state identifier.
    pub ambiguity_id: SidereonPppId,
    /// Typed reason no transmission epoch could be placed.
    pub reason: SidereonPppUnplacedObservationReason,
    /// Unknown reason name when `reason` is `Unknown`; zero-filled otherwise.
    pub unknown_variant: [c_char; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
    /// Whether the reason carries SSR correction magnitudes.
    pub has_size: bool,
    /// Refused orbit correction magnitude in metres; zero when absent.
    pub orbit_m: f64,
    /// Refused clock correction in metres, preserving its sign; zero when absent.
    pub clock_m: f64,
}

/// An observation left out of a PPP solve because an SSR/HAS bias it requires
/// was not resolved.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppSsrBiasExclusion {
    /// Zero-based index of the observation's epoch in the solve's input
    /// epochs.
    pub epoch_index: usize,
    /// Satellite id of the observation.
    pub satellite_id: SidereonPppId,
    /// Ambiguity id of the observation.
    pub ambiguity_id: SidereonPppId,
    /// A required SSR code bias is absent.
    pub code_bias_missing: bool,
    /// A required SSR phase bias is absent.
    pub phase_bias_missing: bool,
    /// Why the recorded biases do not hold at the observation's transmission
    /// time, when the lookup has them but the solve's source does not apply
    /// them there; kind NONE otherwise.
    pub transmit_time_failure: SidereonPppTransmitTimeFailure,
    /// The row the SSR/HAS bias lookup reported for this observation, whose
    /// code and phase statuses state why the bias was not resolved; `present`
    /// is false when the lookup has no row for it.
    pub application: SidereonPppSsrApplication,
}

/// Which kind of transmission-time failure an SSR/HAS bias exclusion carries.
/// Mirrors sidereon_core::precise_positioning::SsrTransmitTimeFailure.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppTransmitTimeFailureKind {
    /// No transmission-time failure.
    None = 0,
    /// The solve's ephemeris source applies no SSR corrections.
    SourceWithoutSsrCorrections = 1,
    /// The transmission time could not be predicted from the solve's source.
    TransmitTimeUnavailable = 2,
    /// The source applies orbit and clock corrections of another solution, or
    /// none, at the transmission time (`applied`).
    OrbitClockSolution = 3,
    /// A recorded bias is not the record available at the transmission time
    /// (`signal`, `bias_status`).
    BiasRecord = 4,
    /// The ephemeris source failed with an error this check has no case for;
    /// sidereon_ppp_*_solution_ssr_bias_exclusion_error_text copies it.
    Source = 5,
    /// A failure a later engine adds; unknown_variant names it.
    Unknown = 999,
}

/// Status of an SSR bias query. Mirrors sidereon_core::ssr::SsrBiasStatus.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSsrBiasStatus {
    Available = 0,
    Missing = 1,
    Unavailable = 2,
    NotYetValid = 3,
    Expired = 4,
    Excluded = 5,
    InvalidEpoch = 6,
    PhaseDiscontinuityNeedsReset = 7,
    UnknownSignal = 8,
    /// A status a later engine adds; the struct's unknown_variant names it.
    Unknown = 999,
}

/// Status of an SSR ionosphere-free bias combination. Mirrors
/// sidereon_core::precise_positioning::SsrIfCombinationStatus.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppSsrIfCombinationStatus {
    Applied = 0,
    OptedOut = 1,
    SignalUnavailable = 2,
    InvalidFrequencies = 3,
    ObservationSignalsUnknown = 4,
    CarrierUnresolved = 5,
    ObservationFrequencyMismatch = 6,
    IncompatibleSourceOrSolution = 7,
    IncompatibleIod = 8,
    OrbitClockSolutionUnavailable = 9,
    OrbitClockSolutionMismatch = 10,
    SatelliteExcluded = 11,
    TransmitTimeUnavailable = 12,
    PhaseDiscontinuityNeedsReset = 13,
    /// The satellite state read UT1 outside the UT1 table; the struct's
    /// `*_status_ut1` field names the side.
    Ut1OutsideCoverage = 14,
    /// A status a later engine adds; the struct's unknown_variant names it.
    Unknown = 999,
}

/// An SSR orbit/clock/bias solution identity.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSsrSolutionId {
    /// 0 for RTCM SSR, 1 for Galileo HAS, 2 for IGS SSR.
    pub source: u32,
    /// Provider id.
    pub provider_id: u16,
    /// Solution id.
    pub solution_id: u8,
}

/// An SSR bias signal key: a physical signal, or a raw index its source's
/// table assigns no physical signal.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSsrSignalKey {
    /// True for a physical signal (`system` and `code`), false for a raw index
    /// (`system`, `source` and `index`).
    pub is_physical: bool,
    /// The GNSS, a SidereonGnssSystem value.
    pub system: u32,
    /// The RINEX 3 band and attribute of a physical signal, null-terminated.
    pub code: [c_char; 3],
    /// Source of a raw index: 0 for RTCM SSR, 1 for Galileo HAS, 2 for IGS SSR.
    pub source: u32,
    /// The raw index.
    pub index: u8,
}

/// Transmission-time failure of an SSR/HAS bias exclusion.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppTransmitTimeFailure {
    /// Which failure, a SidereonPppTransmitTimeFailureKind value.
    pub kind: u32,
    /// Whether `transmit_time_j2000_s` is present.
    pub has_transmit_time: bool,
    /// Transmission time, seconds since J2000.
    pub transmit_time_j2000_s: f64,
    /// Whether `applied` is present (ORBIT_CLOCK_SOLUTION).
    pub has_applied: bool,
    /// Solution the source applies at the transmission time.
    pub applied: SidereonSsrSolutionId,
    /// Whether `signal` and `bias_status` are present (BIAS_RECORD).
    pub has_signal: bool,
    /// Signal of the record.
    pub signal: SidereonSsrSignalKey,
    /// Status of the query for that signal, a SidereonSsrBiasStatus value.
    pub bias_status: u32,
    /// The engine's name for the first value here that reads UNKNOWN.
    pub unknown_variant: [c_char; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
}

/// One signal's bias query in an SSR application report.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppSsrSignalReport {
    /// Whether the report is present.
    pub present: bool,
    /// The requested physical signal (`is_physical` is true).
    pub signal: SidereonSsrSignalKey,
    /// Query status, a SidereonSsrBiasStatus value.
    pub status: u32,
    /// Whether `source_signal` is present.
    pub has_source_signal: bool,
    /// The raw index of the record found.
    pub source_signal: SidereonSsrSignalKey,
    /// Whether `bias_m` is present.
    pub has_bias_m: bool,
    /// Bias, metres.
    pub bias_m: f64,
    /// Whether `bias_cycles` is present (phase only).
    pub has_bias_cycles: bool,
    /// Bias, cycles (phase only).
    pub bias_cycles: f64,
    /// Whether `solution` is present.
    pub has_solution: bool,
    /// Solution of the record found.
    pub solution: SidereonSsrSolutionId,
    /// Whether `iod_ssr` is present.
    pub has_iod_ssr: bool,
    /// IOD SSR of the record found.
    pub iod_ssr: u8,
    /// The engine's name for `status` when it reads UNKNOWN.
    pub unknown_variant: [c_char; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
}

/// The SSR/HAS bias lookup's row for one observation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppSsrApplication {
    /// Whether the row is present.
    pub present: bool,
    /// Whether `transmit_time_j2000_s` is present.
    pub has_transmit_time: bool,
    /// Transmission time the biases were evaluated at, seconds since J2000.
    pub transmit_time_j2000_s: f64,
    /// Whether `applied_orbit_clock_solution` is present.
    pub has_applied_orbit_clock_solution: bool,
    /// Solution of the orbit and clock corrections the source applies.
    pub applied_orbit_clock_solution: SidereonSsrSolutionId,
    /// Whether the observation states its signals (the four codes below).
    pub has_observation_signals: bool,
    /// Tracking codes of the first and second code and carrier phase.
    pub code1_signal: [c_char; 3],
    pub code2_signal: [c_char; 3],
    pub phase1_signal: [c_char; 3],
    pub phase2_signal: [c_char; 3],
    /// Code combination status, a SidereonPppSsrIfCombinationStatus value.
    pub code_status: u32,
    /// For a UT1_OUTSIDE_COVERAGE code status, the side, a
    /// SidereonUt1Degradation value.
    pub code_status_ut1: u32,
    /// Whether `applied_code_if_m` is present.
    pub has_applied_code_if_m: bool,
    /// Applied code ionosphere-free bias, metres.
    pub applied_code_if_m: f64,
    /// First and second code signal queries.
    pub code1: SidereonPppSsrSignalReport,
    pub code2: SidereonPppSsrSignalReport,
    /// Phase combination status, a SidereonPppSsrIfCombinationStatus value.
    pub phase_status: u32,
    /// For a UT1_OUTSIDE_COVERAGE phase status, the side.
    pub phase_status_ut1: u32,
    /// Whether `applied_phase_if_m` is present.
    pub has_applied_phase_if_m: bool,
    /// Applied phase ionosphere-free bias, metres.
    pub applied_phase_if_m: f64,
    /// First and second phase signal queries.
    pub phase1: SidereonPppSsrSignalReport,
    pub phase2: SidereonPppSsrSignalReport,
    /// The engine's name for the first status here that reads UNKNOWN.
    pub unknown_variant: [c_char; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
}

/// One observation of a PPP solve named by its input epoch and ambiguity id.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppEpochObservation {
    /// Zero-based index of the observation's epoch in the solve's input
    /// epochs.
    pub epoch_index: usize,
    /// Ambiguity id of the observation.
    pub ambiguity_id: SidereonPppId,
}

/// Summary scalars and integer-search metadata for a PPP fixed solution.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppFixedMetadata {
    /// Solver iterations.
    pub iterations: usize,
    /// Whether the fixed re-solve converged.
    pub converged: bool,
    /// Terminal solve status.
    pub status: SidereonPppSolveStatus,
    /// Whether ztd_residual_m is present.
    pub has_ztd_residual_m: bool,
    /// Zenith troposphere residual in meters when present.
    pub ztd_residual_m: f64,
    /// Code residual RMS in meters.
    pub code_rms_m: f64,
    /// Carrier phase residual RMS in meters.
    pub phase_rms_m: f64,
    /// Weighted residual RMS in meters.
    pub weighted_rms_m: f64,
    /// Number of fixed integer ambiguities.
    pub fixed_ambiguity_count: usize,
    /// Number of residual rows.
    pub residual_count: usize,
    /// Number of used satellite or ambiguity ids.
    pub used_sat_count: usize,
    /// Integer ambiguity-fix verdict.
    pub integer_status: SidereonPppIntegerStatus,
    /// Integer ratio.
    pub integer_ratio: f64,
    /// Best integer-search score.
    pub integer_best_score: f64,
    /// Whether integer_second_best_score is present.
    pub has_integer_second_best_score: bool,
    /// Second-best integer-search score when present.
    pub integer_second_best_score: f64,
    /// Number of integer candidates evaluated by the search.
    pub integer_candidates: usize,
    /// Number of solved epochs of the fixed re-solve
    /// (sidereon_ppp_fixed_solution_solved_epochs).
    pub solved_epoch_count: usize,
    /// Number of observations the fixed re-solve left out because an SSR/HAS
    /// bias they require was not resolved
    /// (sidereon_ppp_fixed_solution_ssr_bias_exclusions).
    pub ssr_bias_exclusion_count: usize,
    /// Number of observations the fixed re-solve left out because no
    /// transmission epoch can be placed from them
    /// (sidereon_ppp_fixed_solution_unplaced_observations).
    pub unplaced_observation_count: usize,
}

/// Initialize PPP measurement weights with engine binding defaults.
///
/// Safety: out_weights must point to a SidereonPppMeasurementWeights.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_measurement_weights_init(
    out_weights: *mut SidereonPppMeasurementWeights,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_measurement_weights_init",
        SidereonStatus::Panic,
        || {
            let out_weights = c_try!(require_out(
                out_weights,
                "sidereon_ppp_measurement_weights_init",
                "out_weights"
            ));
            *out_weights = default_ppp_measurement_weights();
            SidereonStatus::Ok
        },
    )
}

/// Initialize PPP troposphere options with engine binding defaults.
///
/// Safety: out_options must point to a SidereonPppTroposphereOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_troposphere_options_init(
    out_options: *mut SidereonPppTroposphereOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_troposphere_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_ppp_troposphere_options_init",
                "out_options"
            ));
            *out_options = default_ppp_troposphere_options();
            SidereonStatus::Ok
        },
    )
}

/// Initialize PPP float solve options with engine binding defaults.
///
/// Safety: out_options must point to a SidereonPppFloatOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_options_init(
    out_options: *mut SidereonPppFloatOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_float_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_out(
                out_options,
                "sidereon_ppp_float_options_init",
                "out_options"
            ));
            *out_options = default_ppp_float_options();
            SidereonStatus::Ok
        },
    )
}

/// Initialize PPP range corrections as disabled.
///
/// Safety: out_corrections must point to a SidereonPppRangeCorrections.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_range_corrections_init(
    out_corrections: *mut SidereonPppRangeCorrections,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_range_corrections_init",
        SidereonStatus::Panic,
        || {
            let out_corrections = c_try!(require_out(
                out_corrections,
                "sidereon_ppp_range_corrections_init",
                "out_corrections"
            ));
            *out_corrections = default_ppp_range_corrections();
            SidereonStatus::Ok
        },
    )
}

/// Initialize PPP fixed ambiguity options with engine binding defaults.
///
/// Safety: out_options must point to a SidereonPppFixedAmbiguityOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_ambiguity_options_init(
    out_options: *mut SidereonPppFixedAmbiguityOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_fixed_ambiguity_options_init",
        SidereonStatus::Panic,
        || {
            let out_options = c_try!(require_uninit_out(
                out_options,
                "sidereon_ppp_fixed_ambiguity_options_init",
                "out_options"
            ));
            out_options.write(default_ppp_fixed_ambiguity_options());
            SidereonStatus::Ok
        },
    )
}

/// Copy the PPP float ECEF position into out_xyz.
///
/// Safety: sol must be a live solution handle; out_xyz must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_position(
    sol: *const SidereonPppFloatSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_ppp_float_solution_position",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_xyz,
                "sidereon_ppp_float_solution_position",
                "out_xyz"
            ));
            zero_f64_prefix(out_xyz, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_float_solution_position",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_ppp_float_solution_position",
                "out_xyz",
                out_xyz,
                len,
                &sol.inner.position_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP float position covariance outputs into *out.
///
/// Safety: sol must be a live solution handle; out must point to a
/// SidereonPppPositionCovariances.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_position_covariances(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppPositionCovariances,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_float_solution_position_covariances",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_ppp_float_solution_position_covariances",
                "out"
            ));
            *out = empty_ppp_position_covariances();
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_float_solution_position_covariances",
                "solution"
            ));
            *out = ppp_float_position_covariances(&sol.inner);
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP float temporal-correlation covariance metadata into *out.
///
/// Safety: sol must be a live solution handle; out must point to a
/// SidereonPppTemporalCorrelation.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_temporal_correlation(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppTemporalCorrelation,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_float_solution_temporal_correlation",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_ppp_float_solution_temporal_correlation",
                "out"
            ));
            *out = empty_ppp_temporal_correlation();
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_float_solution_temporal_correlation",
                "solution"
            ));
            *out = ppp_temporal_correlation_to_c(&sol.inner.temporal_correlation);
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP float north/east troposphere gradient output into *out.
///
/// Safety: sol must be a live solution handle; out must point to a
/// SidereonPppTropoGradientEstimate.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_tropo_gradient(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppTropoGradientEstimate,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_float_solution_tropo_gradient",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_ppp_float_solution_tropo_gradient",
                "out"
            ));
            *out = empty_ppp_tropo_gradient();
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_float_solution_tropo_gradient",
                "solution"
            ));
            *out = ppp_tropo_gradient_to_c(
                sol.inner.tropo_gradient_north_m,
                sol.inner.tropo_gradient_east_m,
                sol.inner.tropo_gradient_covariance_m2,
                sol.inner.formal_tropo_gradient_covariance_m2,
            );
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP float metadata into *out_metadata.
///
/// Safety: sol must be a live solution handle; out_metadata must point to a
/// SidereonPppFloatMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_metadata(
    sol: *const SidereonPppFloatSolution,
    out_metadata: *mut SidereonPppFloatMetadata,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_float_solution_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_ppp_float_solution_metadata",
                "out_metadata"
            ));
            *out_metadata = SidereonPppFloatMetadata {
                iterations: 0,
                converged: false,
                status: SidereonPppSolveStatus::MaxIterations,
                has_ztd_residual_m: false,
                ztd_residual_m: 0.0,
                code_rms_m: 0.0,
                phase_rms_m: 0.0,
                weighted_rms_m: 0.0,
                ambiguity_count: 0,
                residual_count: 0,
                used_sat_count: 0,
                solved_epoch_count: 0,
                ssr_bias_exclusion_count: 0,
                unplaced_observation_count: 0,
                residual_screen: false,
                residual_screen_removal_count: 0,
                solve_options: ppp_float_solve_options_to_c(
                    &sidereon_core::precise_positioning::FloatSolveOptions::default(),
                ),
            };
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_float_solution_metadata",
                "solution"
            ));
            *out_metadata = ppp_float_metadata(&sol.inner);
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP float ambiguity estimates in meters. Uses the variable-length
/// output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_ambiguities(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_ppp_float_solution_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ppp_float_solution_ambiguities",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_float_solution_ambiguities",
                "solution"
            ));
            let values = ppp_ambiguities_to_c(&sol.inner.ambiguities_m);
            c_try!(copy_prefix_to_c(
                "sidereon_ppp_float_solution_ambiguities",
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

/// Copy used PPP ids from a PPP float solution into 65-byte SidereonPppId
/// tokens. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_used_ids(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppId,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_ppp_float_solution_used_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ppp_float_solution_used_ids",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_float_solution_used_ids",
                "solution"
            ));
            let values = c_try!(ppp_used_id_tokens(
                "sidereon_ppp_float_solution_used_ids",
                &sol.inner.used_sats
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_ppp_float_solution_used_ids",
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

/// Copy used satellite ids from a PPP float solution into 17-byte satellite
/// tokens. This legacy accessor returns InvalidArgument if any used PPP id is
/// longer than SidereonSatelliteToken can represent; use
/// sidereon_ppp_float_solution_used_ids for full-width PPP ambiguity ids. Uses
/// the variable-length output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_used_sat_ids(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_ppp_float_solution_used_sat_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ppp_float_solution_used_sat_ids",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_float_solution_used_sat_ids",
                "solution"
            ));
            let values = c_try!(ppp_used_satellite_tokens(
                "sidereon_ppp_float_solution_used_sat_ids",
                &sol.inner.used_sats
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_ppp_float_solution_used_sat_ids",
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

/// Copy the PPP fixed ECEF position into out_xyz.
///
/// Safety: sol must be a live solution handle; out_xyz must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_position(
    sol: *const SidereonPppFixedSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_ppp_fixed_solution_position",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_xyz,
                "sidereon_ppp_fixed_solution_position",
                "out_xyz"
            ));
            zero_f64_prefix(out_xyz, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_position",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_ppp_fixed_solution_position",
                "out_xyz",
                out_xyz,
                len,
                &sol.inner.position_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP fixed position covariance outputs into *out.
///
/// Safety: sol must be a live solution handle; out must point to a
/// SidereonPppPositionCovariances.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_position_covariances(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonPppPositionCovariances,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_fixed_solution_position_covariances",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_ppp_fixed_solution_position_covariances",
                "out"
            ));
            *out = empty_ppp_position_covariances();
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_position_covariances",
                "solution"
            ));
            *out = ppp_fixed_position_covariances(&sol.inner);
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP fixed temporal-correlation covariance metadata into *out.
///
/// Safety: sol must be a live solution handle; out must point to a
/// SidereonPppTemporalCorrelation.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_temporal_correlation(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonPppTemporalCorrelation,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_fixed_solution_temporal_correlation",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_ppp_fixed_solution_temporal_correlation",
                "out"
            ));
            *out = empty_ppp_temporal_correlation();
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_temporal_correlation",
                "solution"
            ));
            *out = ppp_temporal_correlation_to_c(&sol.inner.temporal_correlation);
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP fixed north/east troposphere gradient output into *out.
///
/// Safety: sol must be a live solution handle; out must point to a
/// SidereonPppTropoGradientEstimate.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_tropo_gradient(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonPppTropoGradientEstimate,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_fixed_solution_tropo_gradient",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(
                out,
                "sidereon_ppp_fixed_solution_tropo_gradient",
                "out"
            ));
            *out = empty_ppp_tropo_gradient();
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_tropo_gradient",
                "solution"
            ));
            *out = ppp_tropo_gradient_to_c(
                sol.inner.tropo_gradient_north_m,
                sol.inner.tropo_gradient_east_m,
                sol.inner.tropo_gradient_covariance_m2,
                sol.inner.formal_tropo_gradient_covariance_m2,
            );
            SidereonStatus::Ok
        },
    )
}

/// Copy the embedded PPP float ECEF position from a fixed solution into
/// out_xyz.
///
/// Safety: sol must be a live solution handle; out_xyz must point to at least
/// len writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_float_position(
    sol: *const SidereonPppFixedSolution,
    out_xyz: *mut f64,
    len: usize,
) -> SidereonStatus {
    clear_outputs!([out_xyz => len.min(3)], [sol]);
    ffi_boundary(
        "sidereon_ppp_fixed_solution_float_position",
        SidereonStatus::Panic,
        || {
            c_try!(require_out(
                out_xyz,
                "sidereon_ppp_fixed_solution_float_position",
                "out_xyz"
            ));
            zero_f64_prefix(out_xyz, len, 3);
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_float_position",
                "solution"
            ));
            c_try!(copy_exact_f64s(
                "sidereon_ppp_fixed_solution_float_position",
                "out_xyz",
                out_xyz,
                len,
                &sol.inner.float_solution.position_m,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP fixed metadata into *out_metadata.
///
/// Safety: sol must be a live solution handle; out_metadata must point to a
/// SidereonPppFixedMetadata.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_metadata(
    sol: *const SidereonPppFixedSolution,
    out_metadata: *mut SidereonPppFixedMetadata,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_fixed_solution_metadata",
        SidereonStatus::Panic,
        || {
            let out_metadata = c_try!(require_out(
                out_metadata,
                "sidereon_ppp_fixed_solution_metadata",
                "out_metadata"
            ));
            *out_metadata = SidereonPppFixedMetadata {
                iterations: 0,
                converged: false,
                status: SidereonPppSolveStatus::MaxIterations,
                has_ztd_residual_m: false,
                ztd_residual_m: 0.0,
                code_rms_m: 0.0,
                phase_rms_m: 0.0,
                weighted_rms_m: 0.0,
                fixed_ambiguity_count: 0,
                residual_count: 0,
                used_sat_count: 0,
                integer_status: SidereonPppIntegerStatus::NotFixed,
                integer_ratio: 0.0,
                integer_best_score: 0.0,
                has_integer_second_best_score: false,
                integer_second_best_score: 0.0,
                integer_candidates: 0,
                solved_epoch_count: 0,
                ssr_bias_exclusion_count: 0,
                unplaced_observation_count: 0,
            };
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_metadata",
                "solution"
            ));
            *out_metadata = ppp_fixed_metadata(&sol.inner);
            SidereonStatus::Ok
        },
    )
}

/// Copy PPP fixed integer ambiguities. Uses the variable-length output
/// contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_fixed_ambiguities(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonPppFixedAmbiguity,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_ppp_fixed_solution_fixed_ambiguities",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ppp_fixed_solution_fixed_ambiguities",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_fixed_ambiguities",
                "solution"
            ));
            let values = c_try!(ppp_fixed_ambiguities_to_c(
                "sidereon_ppp_fixed_solution_fixed_ambiguities",
                &sol.inner
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_ppp_fixed_solution_fixed_ambiguities",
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

/// Copy used PPP ids from a PPP fixed solution into 65-byte SidereonPppId
/// tokens. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_used_ids(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonPppId,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_ppp_fixed_solution_used_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ppp_fixed_solution_used_ids",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_used_ids",
                "solution"
            ));
            let values = c_try!(ppp_used_id_tokens(
                "sidereon_ppp_fixed_solution_used_ids",
                &sol.inner.used_sats
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_ppp_fixed_solution_used_ids",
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

/// Copy used satellite ids from a PPP fixed solution into 17-byte satellite
/// tokens. This legacy accessor returns InvalidArgument if any used PPP id is
/// longer than SidereonSatelliteToken can represent; use
/// sidereon_ppp_fixed_solution_used_ids for full-width PPP ambiguity ids. Uses
/// the variable-length output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_used_sat_ids(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(
        "sidereon_ppp_fixed_solution_used_sat_ids",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ppp_fixed_solution_used_sat_ids",
                out_written,
                out_required
            ));
            let sol = c_try!(require_ref(
                sol,
                "sidereon_ppp_fixed_solution_used_sat_ids",
                "solution"
            ));
            let values = c_try!(ppp_used_satellite_tokens(
                "sidereon_ppp_fixed_solution_used_sat_ids",
                &sol.inner.used_sats
            ));
            c_try!(copy_prefix_to_c(
                "sidereon_ppp_fixed_solution_used_sat_ids",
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

/// Copy the input epoch index of each solved epoch, ascending. An input epoch left with no
/// observations by the elevation cutoff, SSR/HAS bias exclusion or the residual screen is not
/// solved and is absent. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_solved_epochs(
    sol: *const SidereonPppFloatSolution,
    out: *mut usize,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_float_solution_solved_epochs";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = sol.inner.solved_epoch_indices.clone();
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Copy the receiver clock, metres, of each solved epoch, in the order of
/// the solved epochs. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_epoch_clocks(
    sol: *const SidereonPppFloatSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_float_solution_epoch_clocks";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = sol.inner.epoch_clocks_m.clone();
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Copy the observations left out because an SSR/HAS bias they require was
/// not resolved, in epoch and observation order. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_ssr_bias_exclusions(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppSsrBiasExclusion,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_float_solution_ssr_bias_exclusions";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = c_try!(sol
            .inner
            .ssr_bias_exclusions
            .iter()
            .map(|value| ppp_ssr_bias_exclusion_to_c(fn_name, value))
            .collect::<Result<Vec<_>, _>>());
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Copy the input epoch index of each solved epoch, ascending. An input epoch left with no
/// observations by the elevation cutoff, SSR/HAS bias exclusion or the residual screen is not
/// solved and is absent. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_solved_epochs(
    sol: *const SidereonPppFixedSolution,
    out: *mut usize,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_fixed_solution_solved_epochs";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = sol.inner.solved_epoch_indices.clone();
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Copy the receiver clock, metres, of each solved epoch, in the order of
/// the solved epochs. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_epoch_clocks(
    sol: *const SidereonPppFixedSolution,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_fixed_solution_epoch_clocks";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = sol.inner.epoch_clocks_m.clone();
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Copy the observations left out because an SSR/HAS bias they require was
/// not resolved, in epoch and observation order. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_ssr_bias_exclusions(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonPppSsrBiasExclusion,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_fixed_solution_ssr_bias_exclusions";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = c_try!(sol
            .inner
            .ssr_bias_exclusions
            .iter()
            .map(|value| ppp_ssr_bias_exclusion_to_c(fn_name, value))
            .collect::<Result<Vec<_>, _>>());
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Copy the observations the solve left out before solving because no
/// transmission epoch can be placed from them, with the reason. Uses the
/// variable-length output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_unplaced_observations(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppUnplacedObservation,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_float_solution_unplaced_observations";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = c_try!(ppp_unplaced_observations_to_c(
            fn_name,
            &sol.inner.unplaced_observations
        ));
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Copy unplaced float-solve observations with optional strict-SSR size values.
/// The existing record and accessor retain their ABI.
///
/// # Safety
/// `sol` must be live; output and count pointers must meet the variable-length
/// buffer contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_unplaced_observations_v2(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppUnplacedObservationV2,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_solution_unplaced_observations_v2";
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let sol = c_try!(require_ref(sol, FN, "solution"));
        let values = c_try!(ppp_unplaced_observations_v2_to_c(
            FN,
            &sol.inner.unplaced_observations
        ));
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy the observations the solve left out before solving because no
/// transmission epoch can be placed from them, with the reason. Uses the
/// variable-length output contract documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_unplaced_observations(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonPppUnplacedObservation,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_fixed_solution_unplaced_observations";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = c_try!(ppp_unplaced_observations_to_c(
            fn_name,
            &sol.inner.unplaced_observations
        ));
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Copy unplaced fixed-solve observations with optional strict-SSR size values.
/// The existing record and accessor retain their ABI.
///
/// # Safety
/// `sol` must be live; output and count pointers must meet the variable-length
/// buffer contract.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_unplaced_observations_v2(
    sol: *const SidereonPppFixedSolution,
    out: *mut SidereonPppUnplacedObservationV2,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_fixed_solution_unplaced_observations_v2";
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let sol = c_try!(require_ref(sol, FN, "solution"));
        let values = c_try!(ppp_unplaced_observations_v2_to_c(
            FN,
            &sol.inner.unplaced_observations
        ));
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy the source error of SSR/HAS bias exclusion `index` (kind SOURCE), not
/// null-terminated, under the variable-length output contract. Empty for any
/// other kind.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable bytes or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_ssr_bias_exclusion_error_text(
    sol: *const SidereonPppFloatSolution,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_float_solution_ssr_bias_exclusion_error_text";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let Some(exclusion) = sol.inner.ssr_bias_exclusions.get(index) else {
            set_last_error(format!(
                "{fn_name}: index {index} out of range ({} exclusions)",
                sol.inner.ssr_bias_exclusions.len()
            ));
            return SidereonStatus::InvalidArgument;
        };
        let text = match &exclusion.transmit_time_failure {
            Some(sidereon_core::precise_positioning::SsrTransmitTimeFailure::Source {
                error,
                ..
            }) => error.to_string(),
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

/// Copy the source error of SSR/HAS bias exclusion `index` (kind SOURCE), not
/// null-terminated, under the variable-length output contract. Empty for any
/// other kind.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable bytes or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_ssr_bias_exclusion_error_text(
    sol: *const SidereonPppFixedSolution,
    index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_fixed_solution_ssr_bias_exclusion_error_text";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let Some(exclusion) = sol.inner.ssr_bias_exclusions.get(index) else {
            set_last_error(format!(
                "{fn_name}: index {index} out of range ({} exclusions)",
                sol.inner.ssr_bias_exclusions.len()
            ));
            return SidereonStatus::InvalidArgument;
        };
        let text = match &exclusion.transmit_time_failure {
            Some(sidereon_core::precise_positioning::SsrTransmitTimeFailure::Source {
                error,
                ..
            }) => error.to_string(),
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

/// Copy the observations the residual screen removed from the accepted
/// solution. The fixed solve leaves them out too. Uses the variable-length output contract documented at the top of
/// the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_residual_screen_removals(
    sol: *const SidereonPppFloatSolution,
    out: *mut SidereonPppEpochObservation,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [sol]);
    let fn_name = "sidereon_ppp_float_solution_residual_screen_removals";
    ffi_boundary(fn_name, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(fn_name, out_written, out_required));
        let sol = c_try!(require_ref(sol, fn_name, "solution"));
        let values = c_try!(ppp_epoch_observations_to_c(
            fn_name,
            &sol.inner.residual_screen_removals
        ));
        c_try!(copy_prefix_to_c(
            fn_name,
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

/// Release a PPP float solution handle. Null is a no-op. A non-null handle must
/// come from sidereon_solve_ppp_float and must be freed exactly once with this
/// function.
///
/// Safety: sol must be NULL or a live handle from sidereon_solve_ppp_float.
/// Passing a handle after it has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_free(sol: *mut SidereonPppFloatSolution) {
    ffi_boundary("sidereon_ppp_float_solution_free", (), || {
        free_boxed(sol);
    });
}

/// Release a PPP fixed solution handle. Null is a no-op. A non-null handle must
/// come from sidereon_solve_ppp_fixed and must be freed exactly once with this
/// function.
///
/// Safety: sol must be NULL or a live handle from sidereon_solve_ppp_fixed.
/// Passing a handle after it has already been freed is invalid.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_free(sol: *mut SidereonPppFixedSolution) {
    ffi_boundary("sidereon_ppp_fixed_solution_free", (), || {
        free_boxed(sol);
    });
}

/// Number of ocean-loading tidal constituents in a BLQ block (matches
/// sidereon_core::ppp_corrections::NUM_OCEAN_CONSTITUENTS).
pub const SIDEREON_PPP_OCEAN_CONSTITUENTS: usize = 11;

/// A UTC-like civil calendar instant, mirroring
/// sidereon_core::ppp_corrections::CivilDateTime.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCivilDateTime {
    /// Calendar year.
    pub year: i32,
    /// Month (1-12).
    pub month: u8,
    /// Day of month.
    pub day: u8,
    /// Hour (0-23).
    pub hour: u8,
    /// Minute (0-59).
    pub minute: u8,
    /// Second (fractional).
    pub second: f64,
}

/// One satellite observation row for the PPP correction precompute, mirroring
/// sidereon_core::ppp_corrections::PppCorrectionObservation.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppCorrectionObservation {
    /// Null-terminated satellite token, for example G01.
    pub sat_id: *const c_char,
    /// Band-1 carrier frequency, Hz.
    pub freq1_hz: f64,
    /// Band-2 carrier frequency, Hz.
    pub freq2_hz: f64,
    /// Whether glonass_channel is present.
    pub has_glonass_channel: bool,
    /// GLONASS FDMA frequency channel, used when has_glonass_channel.
    pub glonass_channel: i8,
}

/// One receiver epoch and its visible satellite rows, mirroring
/// sidereon_core::ppp_corrections::PppCorrectionEpoch.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppCorrectionEpoch {
    /// Civil UTC epoch.
    pub epoch: SidereonCivilDateTime,
    /// Receiver clock epoch in J2000 seconds.
    pub t_rx_j2000_s: f64,
    /// Pointer to observation_count SidereonPppCorrectionObservation.
    pub observations: *const SidereonPppCorrectionObservation,
    /// Number of observation rows.
    pub observation_count: usize,
}

/// Solid-Earth pole-tide options, mirroring
/// sidereon_core::ppp_corrections::PoleTideOptions.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPoleTideOptions {
    /// IERS polar motion x of the date (arcsec).
    pub xp_arcsec: f64,
    /// IERS polar motion y of the date (arcsec).
    pub yp_arcsec: f64,
}

/// Ocean-loading BLQ coefficients, mirroring
/// sidereon_core::ppp_corrections::OceanLoadingBlq. Both arrays are
/// [3][SIDEREON_PPP_OCEAN_CONSTITUENTS]: row 0 radial, 1 west, 2 south.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonOceanLoadingBlq {
    /// Constituent amplitudes (m).
    pub amplitude_m: [[f64; SIDEREON_PPP_OCEAN_CONSTITUENTS]; 3],
    /// Constituent Greenwich phase lags (degrees, positive lag).
    pub phase_deg: [[f64; SIDEREON_PPP_OCEAN_CONSTITUENTS]; 3],
}

/// One non-azimuthal PCV sample pair (the two-tuple in
/// SatelliteAntennaFrequency::noazi_pcv_m).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNoaziPcvSample {
    /// First tuple element (zenith-angle node, degrees).
    pub a: f64,
    /// Second tuple element (PCV value, meters).
    pub b: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppCodeBiasSystemPair {
    /// GNSS system code, one of SidereonGnssSystem.
    pub system: u32,
    /// First RINEX observable code.
    pub obs1: *const c_char,
    /// Second RINEX observable code.
    pub obs2: *const c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppCodeBiasSatellitePair {
    /// Null-terminated satellite token.
    pub sat_id: *const c_char,
    /// First RINEX observable code.
    pub obs1: *const c_char,
    /// Second RINEX observable code.
    pub obs2: *const c_char,
}

/// PPP correction precompute switches, mirroring
/// sidereon_core::ppp_corrections::PppCorrectionsOptions. The has_* flags gate
/// each optional sub-structure.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppCorrectionsOptions {
    /// Enable the solid-Earth tide.
    pub solid_earth_tide: bool,
    /// Whether pole_tide is enabled.
    pub has_pole_tide: bool,
    /// Pole-tide options when has_pole_tide.
    pub pole_tide: SidereonPoleTideOptions,
    /// Whether ocean_loading is enabled.
    pub has_ocean_loading: bool,
    /// Ocean-loading BLQ block when has_ocean_loading.
    pub ocean_loading: SidereonOceanLoadingBlq,
    /// Enable carrier phase wind-up.
    pub phase_windup: bool,
    /// Whether satellite_antenna is enabled.
    pub has_satellite_antenna: bool,
    /// Pointer to a SidereonSatelliteAntennaOptions when has_satellite_antenna.
    pub satellite_antenna: *const SidereonSatelliteAntennaOptions,
    /// Whether code_bias is enabled.
    pub has_code_bias: bool,
    /// Parsed Bias-SINEX or DCB product when has_code_bias.
    pub code_bias: *const SidereonBiasSet,
    /// System default observable pairs.
    pub code_bias_system_pairs: *const SidereonPppCodeBiasSystemPair,
    /// Number of system default observable pairs.
    pub code_bias_system_pair_count: usize,
    /// Per-satellite observable-pair overrides.
    pub code_bias_satellite_pairs: *const SidereonPppCodeBiasSatellitePair,
    /// Number of per-satellite observable-pair overrides.
    pub code_bias_satellite_pair_count: usize,
    /// Whether code_bias_clock_reference_pairs overrides the product metadata.
    pub has_code_bias_clock_reference: bool,
    /// Optional clock-reference observable pairs by system.
    pub code_bias_clock_reference_pairs: *const SidereonPppCodeBiasSystemPair,
    /// Number of clock-reference observable pairs.
    pub code_bias_clock_reference_pair_count: usize,
}

/// An epoch-indexed vector correction, mirroring
/// sidereon_core::ppp_corrections::EpochVectorCorrection.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEpochVectorCorrection {
    /// Index into the input epoch slice.
    pub epoch_index: usize,
    /// Correction vector, meters (ECEF).
    pub vector_m: [f64; 3],
}

/// An epoch-indexed per-satellite scalar correction, mirroring
/// sidereon_core::ppp_corrections::SatScalarCorrection.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatScalarCorrection {
    /// Null-terminated satellite token.
    pub sat_id: [c_char; 17],
    /// Index into the input epoch slice.
    pub epoch_index: usize,
    /// Correction value, meters.
    pub value_m: f64,
}

/// An epoch-indexed per-satellite vector correction, mirroring
/// sidereon_core::ppp_corrections::SatVectorCorrection.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonSatVectorCorrection {
    /// Null-terminated satellite token.
    pub sat_id: [c_char; 17],
    /// Index into the input epoch slice.
    pub epoch_index: usize,
    /// Correction vector, meters (ECEF).
    pub vector_m: [f64; 3],
}

/// Precomputed PPP correction tables. Opaque to C. Create with
/// sidereon_ppp_corrections_build and release with
/// sidereon_ppp_corrections_free.
pub struct SidereonPppCorrections {
    pub(crate) inner: PppCorrectionsInner,
    pub(crate) degraded: SidereonPppCorrectionsDegradeReason,
}

/// Indexed correction lookup consumed by precise-positioning solves. This
/// owned handle exposes the correction tables; sidereon_ppp_correction_lookup_ssr_biases
/// copies the biases of an SSR stream.
pub struct SidereonPppCorrectionLookup {
    pub(crate) inner: sidereon_core::precise_positioning::PppCorrectionLookup,
    pub(crate) degraded: SidereonPppCorrectionsDegradeReason,
}

/// Non-SSR correction-table enablement copied from a PPP correction lookup.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppCorrectionLookupFlags {
    /// Solid-Earth tide entries are required.
    pub tide_enabled: bool,
    /// Pole-tide entries are required.
    pub pole_tide_enabled: bool,
    /// Ocean-loading entries are required.
    pub ocean_loading_enabled: bool,
    /// Phase wind-up entries are required.
    pub windup_enabled: bool,
    /// Satellite PCO and PCV entries are required.
    pub satellite_antenna_enabled: bool,
    /// Clock-datum code-bias entries are required.
    pub code_bias_enabled: bool,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppCorrectionsDegradeReason {
    None = 0,
    BeforeCoverage = 1,
    AfterCoverage = 2,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppCorrectionsErrorKind {
    None = 0,
    InvalidInput = 1,
    Epoch = 2,
    Tide = 3,
    PoleTide = 4,
    OceanLoading = 5,
    WindupFrequency = 6,
    SatelliteAntennaFrequency = 7,
    Bias = 8,
    CodeBiasObservable = 9,
}

/// Build static PPP correction tables for a precise-orbit (SP3) arc. On success
/// writes a newly owned corrections handle; release it with
/// sidereon_ppp_corrections_free. Delegates to
/// sidereon_core::ppp_corrections::build.
///
/// Safety: sp3 is a live handle; epochs points to epoch_count
/// SidereonPppCorrectionEpoch (each with its own observation pointer);
/// receiver_ecef_m points to 3 doubles; options points to a
/// SidereonPppCorrectionsOptions; out points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_build(
    sp3: *const SidereonSp3,
    epochs: *const SidereonPppCorrectionEpoch,
    epoch_count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonPppCorrectionsOptions,
    out: *mut *mut SidereonPppCorrections,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_corrections_build",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_ppp_corrections_build", "out"));
            *out = ptr::null_mut();
            let sp3 = c_try!(require_ref(sp3, "sidereon_ppp_corrections_build", "sp3"));
            let receiver = c_try!(read_vec3(
                "sidereon_ppp_corrections_build",
                "receiver_ecef_m",
                receiver_ecef_m
            ));
            let options = c_try!(require_ref(
                options,
                "sidereon_ppp_corrections_build",
                "options"
            ));
            let epochs = c_try!(ppp_corr_epochs_from_c(
                "sidereon_ppp_corrections_build",
                epochs,
                epoch_count
            ));
            let opts = c_try!(ppp_corrections_options_from_c(
                "sidereon_ppp_corrections_build",
                options
            ));
            match sidereon_core::ppp_corrections::build(&sp3.inner, &epochs, receiver, &opts) {
                Ok(inner) => {
                    write_boxed_handle(
                        out,
                        SidereonPppCorrections {
                            inner,
                            degraded: SidereonPppCorrectionsDegradeReason::None,
                        },
                    );
                    SidereonStatus::Ok
                }
                Err(err) => {
                    let is_ut1_refusal = ut1_refusal(&err);
                    let status = extra_invalid_arg("sidereon_ppp_corrections_build", err);
                    if is_ut1_refusal {
                        SidereonStatus::Ut1OutsideCoverage
                    } else {
                        status
                    }
                }
            }
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_build_with_validity_and_tide_constants(
    sp3: *const SidereonSp3,
    epochs: *const SidereonPppCorrectionEpoch,
    epoch_count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonPppCorrectionsOptions,
    validity_mode: u32,
    tide_constants: u32,
    out_error_kind: *mut SidereonPppCorrectionsErrorKind,
    out: *mut *mut SidereonPppCorrections,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_corrections_build_with_validity_and_tide_constants";
    clear_outputs!(
        [out_error_kind, out],
        [sp3, epochs => epoch_count, receiver_ecef_m => 3, options],
        [crate::ppp_corrections_ranges(options)]
    );
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out_error_kind = c_try!(require_out(out_error_kind, FN, "out_error_kind"));
        *out_error_kind = SidereonPppCorrectionsErrorKind::None;
        let out = c_try!(require_out(out, FN, "out"));
        *out = ptr::null_mut();
        let sp3 = c_try!(require_ref(sp3, FN, "sp3"));
        let receiver = c_try!(read_vec3(FN, "receiver_ecef_m", receiver_ecef_m));
        let options = c_try!(require_ref(options, FN, "options"));
        let epochs = c_try!(ppp_corr_epochs_from_c(FN, epochs, epoch_count));
        let options = c_try!(ppp_corrections_options_from_c(FN, options));
        let validity_mode = match validity_mode {
            value if value == SidereonStationTideValidityMode::Strict as u32 => {
                sidereon_core::astro::time::ValidityMode::Strict
            }
            value if value == SidereonStationTideValidityMode::Permissive as u32 => {
                sidereon_core::astro::time::ValidityMode::Permissive
            }
            other => {
                set_last_error(format!("{FN}: invalid validity_mode {other}"));
                *out_error_kind = SidereonPppCorrectionsErrorKind::InvalidInput;
                return SidereonStatus::InvalidArgument;
            }
        };
        let tide_constants = match tide_constants {
            value if value == SidereonStationTideConstants::Conventions as u32 => {
                sidereon_core::tides::StationTideConstants::Conventions
            }
            value if value == SidereonStationTideConstants::IersRoutine as u32 => {
                sidereon_core::tides::StationTideConstants::IersRoutine
            }
            other => {
                set_last_error(format!("{FN}: invalid tide_constants {other}"));
                *out_error_kind = SidereonPppCorrectionsErrorKind::InvalidInput;
                return SidereonStatus::InvalidArgument;
            }
        };
        if !options.solid_earth_tide
            && tide_constants != sidereon_core::tides::StationTideConstants::default()
        {
            *out_error_kind = SidereonPppCorrectionsErrorKind::InvalidInput;
            c_try!(reject_unused(
                FN,
                "solid_earth_tide",
                &[("tide_constants", true)]
            ));
        }
        match sidereon_core::ppp_corrections::build_with_validity_and_tide_constants(
            &sp3.inner,
            &epochs,
            receiver,
            &options,
            validity_mode,
            tide_constants,
        ) {
            Ok(validated) => {
                let degraded = match validated.degraded {
                    None => SidereonPppCorrectionsDegradeReason::None,
                    Some(sidereon_core::astro::time::DegradeReason::BeforeCoverage) => {
                        SidereonPppCorrectionsDegradeReason::BeforeCoverage
                    }
                    Some(sidereon_core::astro::time::DegradeReason::AfterCoverage) => {
                        SidereonPppCorrectionsDegradeReason::AfterCoverage
                    }
                };
                write_boxed_handle(
                    out,
                    SidereonPppCorrections {
                        inner: validated.value,
                        degraded,
                    },
                );
                SidereonStatus::Ok
            }
            Err(error) => {
                *out_error_kind = ppp_corrections_error_kind(&error);
                set_last_error(format!("{FN}: {error}"));
                if ut1_refusal(&error) {
                    SidereonStatus::Ut1OutsideCoverage
                } else {
                    SidereonStatus::InvalidArgument
                }
            }
        }
    })
}

/// Create an empty, all-disabled indexed PPP correction lookup.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_default(
    out_lookup: *mut *mut SidereonPppCorrectionLookup,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_default";
    clear_outputs!([out_lookup], []);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_lookup, FN, "out_lookup"));
        *out = ptr::null_mut();
        write_boxed_handle(
            out,
            SidereonPppCorrectionLookup {
                inner: sidereon_core::precise_positioning::PppCorrectionLookup::default(),
                degraded: SidereonPppCorrectionsDegradeReason::None,
            },
        );
        SidereonStatus::Ok
    })
}

/// Convert precomputed PPP correction tables into an indexed lookup. Enablement
/// is inferred by the core From implementation from non-empty tables.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_from_corrections(
    corrections: *const SidereonPppCorrections,
    out_lookup: *mut *mut SidereonPppCorrectionLookup,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_from_corrections";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_lookup,
            "out_lookup",
            corrections,
            "corrections"
        ));
        let out = c_try!(require_out(out_lookup, FN, "out_lookup"));
        *out = ptr::null_mut();
        let corrections = c_try!(require_ref(corrections, FN, "corrections"));
        write_boxed_handle(
            out,
            SidereonPppCorrectionLookup {
                inner: corrections.inner.clone().into(),
                degraded: corrections.degraded,
            },
        );
        SidereonStatus::Ok
    })
}

#[allow(clippy::too_many_arguments)]
unsafe fn ppp_correction_lookup_build_impl(
    fn_name: &str,
    sp3: *const SidereonSp3,
    epochs: *const SidereonPppEpoch,
    epoch_count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonPppCorrectionsOptions,
    validity_mode: Option<u32>,
    out_lookup: *mut *mut SidereonPppCorrectionLookup,
) -> SidereonStatus {
    let out = c_try!(require_out(out_lookup, fn_name, "out_lookup"));
    *out = ptr::null_mut();
    let sp3 = c_try!(require_ref(sp3, fn_name, "sp3"));
    let epochs = c_try!(ppp_epochs_from_c(fn_name, epochs, epoch_count));
    let receiver = c_try!(read_vec3(fn_name, "receiver_ecef_m", receiver_ecef_m));
    let options = c_try!(require_ref(options, fn_name, "options"));
    let options = c_try!(ppp_corrections_options_from_c(fn_name, options));
    let result = if let Some(mode) = validity_mode {
        let mode = match mode {
            value if value == SidereonStationTideValidityMode::Strict as u32 => {
                sidereon_core::astro::time::ValidityMode::Strict
            }
            value if value == SidereonStationTideValidityMode::Permissive as u32 => {
                sidereon_core::astro::time::ValidityMode::Permissive
            }
            other => {
                set_last_error(format!("{fn_name}: invalid validity_mode {other}"));
                return SidereonStatus::InvalidArgument;
            }
        };
        sidereon_core::precise_positioning::build_ppp_lookup_with_validity(
            &sp3.inner, &epochs, receiver, &options, mode,
        )
    } else {
        sidereon_core::precise_positioning::build_ppp_lookup(
            &sp3.inner, &epochs, receiver, &options,
        )
        .map(|inner| sidereon_core::astro::time::Validated {
            value: inner,
            degraded: None,
        })
    };
    match result {
        Ok(validated) => {
            let degraded = match validated.degraded {
                None => SidereonPppCorrectionsDegradeReason::None,
                Some(sidereon_core::astro::time::DegradeReason::BeforeCoverage) => {
                    SidereonPppCorrectionsDegradeReason::BeforeCoverage
                }
                Some(sidereon_core::astro::time::DegradeReason::AfterCoverage) => {
                    SidereonPppCorrectionsDegradeReason::AfterCoverage
                }
            };
            write_boxed_handle(
                out,
                SidereonPppCorrectionLookup {
                    inner: validated.value,
                    degraded,
                },
            );
            SidereonStatus::Ok
        }
        Err(error) => {
            set_last_error(format!("{fn_name}: {error}"));
            if ut1_refusal(&error) {
                SidereonStatus::Ut1OutsideCoverage
            } else {
                SidereonStatus::InvalidArgument
            }
        }
    }
}

/// Build indexed PPP correction lookups at the supplied receiver seed position.
#[no_mangle]
pub unsafe extern "C" fn sidereon_build_ppp_lookup(
    sp3: *const SidereonSp3,
    epochs: *const SidereonPppEpoch,
    epoch_count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonPppCorrectionsOptions,
    out_lookup: *mut *mut SidereonPppCorrectionLookup,
) -> SidereonStatus {
    ffi_boundary("sidereon_build_ppp_lookup", SidereonStatus::Panic, || {
        ppp_correction_lookup_build_impl(
            "sidereon_build_ppp_lookup",
            sp3,
            epochs,
            epoch_count,
            receiver_ecef_m,
            options,
            None,
            out_lookup,
        )
    })
}

/// Build indexed PPP correction lookups under an explicit UT1 validity mode.
#[no_mangle]
pub unsafe extern "C" fn sidereon_build_ppp_lookup_with_validity(
    sp3: *const SidereonSp3,
    epochs: *const SidereonPppEpoch,
    epoch_count: usize,
    receiver_ecef_m: *const f64,
    options: *const SidereonPppCorrectionsOptions,
    validity_mode: u32,
    out_lookup: *mut *mut SidereonPppCorrectionLookup,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_build_ppp_lookup_with_validity",
        SidereonStatus::Panic,
        || {
            ppp_correction_lookup_build_impl(
                "sidereon_build_ppp_lookup_with_validity",
                sp3,
                epochs,
                epoch_count,
                receiver_ecef_m,
                options,
                Some(validity_mode),
                out_lookup,
            )
        },
    )
}

#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_degraded_reason(
    corrections: *const SidereonPppCorrections,
    out_reason: *mut SidereonPppCorrectionsDegradeReason,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_corrections_degraded_reason";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_reason, FN, "out_reason"));
        *out = SidereonPppCorrectionsDegradeReason::None;
        let corrections = c_try!(require_ref(corrections, FN, "corrections"));
        *out = corrections.degraded;
        SidereonStatus::Ok
    })
}

/// Read lookup validity degradation and non-SSR enablement flags.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_info(
    lookup: *const SidereonPppCorrectionLookup,
    out_degraded: *mut SidereonPppCorrectionsDegradeReason,
    out_flags: *mut SidereonPppCorrectionLookupFlags,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_info";
    clear_outputs!([out_degraded, out_flags], [lookup]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_degraded,
            "out_degraded",
            lookup,
            "lookup"
        ));
        c_try!(reject_output_overlaps_handle(
            FN,
            out_flags,
            "out_flags",
            lookup,
            "lookup"
        ));
        let degraded = c_try!(require_out(out_degraded, FN, "out_degraded"));
        *degraded = SidereonPppCorrectionsDegradeReason::None;
        let flags = c_try!(require_out(out_flags, FN, "out_flags"));
        *flags = SidereonPppCorrectionLookupFlags {
            tide_enabled: false,
            pole_tide_enabled: false,
            ocean_loading_enabled: false,
            windup_enabled: false,
            satellite_antenna_enabled: false,
            code_bias_enabled: false,
        };
        let lookup = c_try!(require_ref(lookup, FN, "lookup"));
        *degraded = lookup.degraded;
        *flags = SidereonPppCorrectionLookupFlags {
            tide_enabled: lookup.inner.tide_enabled,
            pole_tide_enabled: lookup.inner.pole_tide_enabled,
            ocean_loading_enabled: lookup.inner.ocean_loading_enabled,
            windup_enabled: lookup.inner.windup_enabled,
            satellite_antenna_enabled: lookup.inner.satellite_antenna_enabled,
            code_bias_enabled: lookup.inner.code_bias_enabled,
        };
        SidereonStatus::Ok
    })
}

/// Compare two indexed correction lookups by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_equal(
    left: *const SidereonPppCorrectionLookup,
    right: *const SidereonPppCorrectionLookup,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        let left = c_try!(require_ref(left, FN, "left"));
        let right = c_try!(require_ref(right, FN, "right"));
        *out = left.inner == right.inner && left.degraded == right.degraded;
        SidereonStatus::Ok
    })
}

unsafe fn ppp_lookup_vector_table(
    fn_name: &str,
    table: &BTreeMap<usize, [f64; 3]>,
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    let values: Vec<_> = table
        .iter()
        .map(|(epoch_index, vector_m)| SidereonEpochVectorCorrection {
            epoch_index: *epoch_index,
            vector_m: *vector_m,
        })
        .collect();
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &values,
        out,
        len,
        out_written,
        out_required
    ));
    SidereonStatus::Ok
}

unsafe fn ppp_lookup_scalar_table(
    fn_name: &str,
    table: &BTreeMap<(GnssSatelliteId, usize), f64>,
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    let values: Vec<_> = table
        .iter()
        .map(
            |((sat, epoch_index), value_m)| SidereonSatScalarCorrection {
                sat_id: satellite_token(*sat).bytes,
                epoch_index: *epoch_index,
                value_m: *value_m,
            },
        )
        .collect();
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &values,
        out,
        len,
        out_written,
        out_required
    ));
    SidereonStatus::Ok
}

unsafe fn ppp_lookup_vector_sat_table(
    fn_name: &str,
    table: &BTreeMap<(GnssSatelliteId, usize), [f64; 3]>,
    out: *mut SidereonSatVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    let values: Vec<_> = table
        .iter()
        .map(
            |((sat, epoch_index), vector_m)| SidereonSatVectorCorrection {
                sat_id: satellite_token(*sat).bytes,
                epoch_index: *epoch_index,
                vector_m: *vector_m,
            },
        )
        .collect();
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &values,
        out,
        len,
        out_written,
        out_required
    ));
    SidereonStatus::Ok
}

unsafe fn ppp_lookup_vector_access(
    fn_name: &str,
    lookup: *const SidereonPppCorrectionLookup,
    table: u8,
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    c_try!(ppp_reject_copy_outputs_overlap_handle(
        fn_name,
        lookup,
        "lookup",
        out,
        out_written,
        out_required
    ));
    c_try!(init_copy_counts(fn_name, out_written, out_required));
    let lookup = c_try!(require_ref(lookup, fn_name, "lookup"));
    let values = match table {
        0 => &lookup.inner.tide,
        1 => &lookup.inner.pole_tide,
        _ => &lookup.inner.ocean_loading,
    };
    ppp_lookup_vector_table(fn_name, values, out, len, out_written, out_required)
}

/// Copy solid-Earth tide vectors from a PPP correction lookup.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_tide(
    lookup: *const SidereonPppCorrectionLookup,
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_tide";
    clear_outputs!([out_written, out_required; out => len], [lookup]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        ppp_lookup_vector_access(FN, lookup, 0, out, len, out_written, out_required)
    })
}

/// Copy pole-tide vectors from a PPP correction lookup.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_pole_tide(
    lookup: *const SidereonPppCorrectionLookup,
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_pole_tide";
    clear_outputs!([out_written, out_required; out => len], [lookup]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        ppp_lookup_vector_access(FN, lookup, 1, out, len, out_written, out_required)
    })
}

/// Copy ocean-loading vectors from a PPP correction lookup.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_ocean_loading(
    lookup: *const SidereonPppCorrectionLookup,
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_ocean_loading";
    clear_outputs!([out_written, out_required; out => len], [lookup]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        ppp_lookup_vector_access(FN, lookup, 2, out, len, out_written, out_required)
    })
}

unsafe fn ppp_lookup_scalar_access(
    fn_name: &str,
    lookup: *const SidereonPppCorrectionLookup,
    table: u8,
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    c_try!(ppp_reject_copy_outputs_overlap_handle(
        fn_name,
        lookup,
        "lookup",
        out,
        out_written,
        out_required
    ));
    c_try!(init_copy_counts(fn_name, out_written, out_required));
    let lookup = c_try!(require_ref(lookup, fn_name, "lookup"));
    let values = match table {
        0 => &lookup.inner.windup_m,
        1 => &lookup.inner.sat_pcv_m,
        _ => &lookup.inner.code_bias_m,
    };
    ppp_lookup_scalar_table(fn_name, values, out, len, out_written, out_required)
}

/// Copy phase wind-up values from a PPP correction lookup.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_windup(
    lookup: *const SidereonPppCorrectionLookup,
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_windup";
    clear_outputs!([out_written, out_required; out => len], [lookup]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        ppp_lookup_scalar_access(FN, lookup, 0, out, len, out_written, out_required)
    })
}

/// Copy satellite PCV values from a PPP correction lookup.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_sat_pcv(
    lookup: *const SidereonPppCorrectionLookup,
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_sat_pcv";
    clear_outputs!([out_written, out_required; out => len], [lookup]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        ppp_lookup_scalar_access(FN, lookup, 1, out, len, out_written, out_required)
    })
}

/// Copy clock-datum code-bias values from a PPP correction lookup.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_code_bias(
    lookup: *const SidereonPppCorrectionLookup,
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_code_bias";
    clear_outputs!([out_written, out_required; out => len], [lookup]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        ppp_lookup_scalar_access(FN, lookup, 2, out, len, out_written, out_required)
    })
}

/// Copy satellite/epoch PCO vectors from a PPP correction lookup.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_sat_pco_ecef(
    lookup: *const SidereonPppCorrectionLookup,
    out: *mut SidereonSatVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_correction_lookup_sat_pco_ecef";
    clear_outputs!([out_written, out_required; out => len], [lookup]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_copy_outputs_overlap_handle(
            FN,
            lookup,
            "lookup",
            out,
            out_written,
            out_required
        ));
        c_try!(init_copy_counts(FN, out_written, out_required));
        let lookup = c_try!(require_ref(lookup, FN, "lookup"));
        ppp_lookup_vector_sat_table(
            FN,
            &lookup.inner.sat_pco_ecef,
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// Release an indexed PPP correction lookup. NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_correction_lookup_free(
    lookup: *mut SidereonPppCorrectionLookup,
) {
    free_boxed(lookup);
}

fn ppp_corrections_error_kind(
    error: &sidereon_core::ppp_corrections::PppCorrectionsError,
) -> SidereonPppCorrectionsErrorKind {
    use sidereon_core::ppp_corrections::PppCorrectionsError as Error;
    match error {
        Error::InvalidInput { .. } => SidereonPppCorrectionsErrorKind::InvalidInput,
        Error::Epoch { .. } => SidereonPppCorrectionsErrorKind::Epoch,
        Error::Tide { .. } => SidereonPppCorrectionsErrorKind::Tide,
        Error::PoleTide { .. } => SidereonPppCorrectionsErrorKind::PoleTide,
        Error::OceanLoading { .. } => SidereonPppCorrectionsErrorKind::OceanLoading,
        Error::WindupFrequency { .. } => SidereonPppCorrectionsErrorKind::WindupFrequency,
        Error::SatelliteAntennaFrequency { .. } => {
            SidereonPppCorrectionsErrorKind::SatelliteAntennaFrequency
        }
        Error::Bias { .. } => SidereonPppCorrectionsErrorKind::Bias,
        Error::CodeBiasObservable { .. } => SidereonPppCorrectionsErrorKind::CodeBiasObservable,
    }
}

/// Release a PPP corrections handle.
///
/// Safety: corrections must be a handle from sidereon_ppp_corrections_build or
/// NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_free(corrections: *mut SidereonPppCorrections) {
    free_boxed(corrections);
}

// cbindgen does not expand macros, so the reader entry points are written out
// explicitly and delegate to these shared bodies.

/// Copy the solid-Earth tide correction table (epoch-indexed vectors, meters
/// ECEF). Variable-length output contract.
///
/// Safety: corrections is a live handle; out points to len
/// SidereonEpochVectorCorrection or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_tide(
    corrections: *const SidereonPppCorrections,
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [corrections]);
    ffi_boundary(
        "sidereon_ppp_corrections_tide",
        SidereonStatus::Panic,
        || {
            let corrections = c_try!(require_ref(
                corrections,
                "sidereon_ppp_corrections_tide",
                "corrections"
            ));
            ppp_corrections_emit_vector(
                "sidereon_ppp_corrections_tide",
                &corrections.inner.tide,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Copy the solid-Earth pole-tide correction table. Variable-length output
/// contract.
///
/// Safety: corrections is a live handle; out points to len
/// SidereonEpochVectorCorrection or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_pole_tide(
    corrections: *const SidereonPppCorrections,
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [corrections]);
    ffi_boundary(
        "sidereon_ppp_corrections_pole_tide",
        SidereonStatus::Panic,
        || {
            let corrections = c_try!(require_ref(
                corrections,
                "sidereon_ppp_corrections_pole_tide",
                "corrections"
            ));
            ppp_corrections_emit_vector(
                "sidereon_ppp_corrections_pole_tide",
                &corrections.inner.pole_tide,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Copy the ocean-tide-loading correction table. Variable-length output
/// contract.
///
/// Safety: corrections is a live handle; out points to len
/// SidereonEpochVectorCorrection or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_ocean_loading(
    corrections: *const SidereonPppCorrections,
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [corrections]);
    ffi_boundary(
        "sidereon_ppp_corrections_ocean_loading",
        SidereonStatus::Panic,
        || {
            let corrections = c_try!(require_ref(
                corrections,
                "sidereon_ppp_corrections_ocean_loading",
                "corrections"
            ));
            ppp_corrections_emit_vector(
                "sidereon_ppp_corrections_ocean_loading",
                &corrections.inner.ocean_loading,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Copy the carrier phase wind-up correction table (per-satellite scalars,
/// meters). Variable-length output contract.
///
/// Safety: corrections is a live handle; out points to len
/// SidereonSatScalarCorrection or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_windup(
    corrections: *const SidereonPppCorrections,
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [corrections]);
    ffi_boundary(
        "sidereon_ppp_corrections_windup",
        SidereonStatus::Panic,
        || {
            let corrections = c_try!(require_ref(
                corrections,
                "sidereon_ppp_corrections_windup",
                "corrections"
            ));
            ppp_corrections_emit_scalar(
                "sidereon_ppp_corrections_windup",
                &corrections.inner.windup_m,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Copy the per-satellite antenna phase-center-variation correction table
/// (scalars, meters). Variable-length output contract.
///
/// Safety: corrections is a live handle; out points to len
/// SidereonSatScalarCorrection or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_sat_pcv(
    corrections: *const SidereonPppCorrections,
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [corrections]);
    ffi_boundary(
        "sidereon_ppp_corrections_sat_pcv",
        SidereonStatus::Panic,
        || {
            let corrections = c_try!(require_ref(
                corrections,
                "sidereon_ppp_corrections_sat_pcv",
                "corrections"
            ));
            ppp_corrections_emit_scalar(
                "sidereon_ppp_corrections_sat_pcv",
                &corrections.inner.sat_pcv_m,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Copy the per-satellite code-bias correction table (scalars, meters).
/// Variable-length output contract.
///
/// Safety: corrections is a live handle; out points to len
/// SidereonSatScalarCorrection or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_code_bias(
    corrections: *const SidereonPppCorrections,
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [corrections]);
    ffi_boundary(
        "sidereon_ppp_corrections_code_bias",
        SidereonStatus::Panic,
        || {
            let corrections = c_try!(require_ref(
                corrections,
                "sidereon_ppp_corrections_code_bias",
                "corrections"
            ));
            ppp_corrections_emit_scalar(
                "sidereon_ppp_corrections_code_bias",
                &corrections.inner.code_bias_m,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Copy the epoch-indexed per-satellite antenna phase-center-offset vector table.
/// Variable-length output contract.
///
/// Safety: corrections is a live handle; out points to len
/// SidereonSatVectorCorrection or NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_corrections_sat_pco_ecef(
    corrections: *const SidereonPppCorrections,
    out: *mut SidereonSatVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [corrections]);
    ffi_boundary(
        "sidereon_ppp_corrections_sat_pco_ecef",
        SidereonStatus::Panic,
        || {
            c_try!(init_copy_counts(
                "sidereon_ppp_corrections_sat_pco_ecef",
                out_written,
                out_required
            ));
            let corrections = c_try!(require_ref(
                corrections,
                "sidereon_ppp_corrections_sat_pco_ecef",
                "corrections"
            ));
            let mapped: Vec<SidereonSatVectorCorrection> = corrections
                .inner
                .sat_pco_ecef
                .iter()
                .map(|c| {
                    let mut sat_id = [0 as c_char; 17];
                    write_sat_token_buf(&mut sat_id, &c.sat);
                    SidereonSatVectorCorrection {
                        sat_id,
                        epoch_index: c.epoch_index,
                        vector_m: c.vector_m,
                    }
                })
                .collect();
            c_try!(copy_prefix_to_c(
                "sidereon_ppp_corrections_sat_pco_ecef",
                "out",
                &mapped,
                out,
                len,
                out_written,
                out_required,
            ));
            SidereonStatus::Ok
        },
    )
}

/// Write the float solution's posterior variance factor.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_posterior_variance_factor(
    solution: *const SidereonPppFloatSolution,
    out_value: *mut f64,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_solution_posterior_variance_factor";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_value,
            "out_value",
            solution,
            "solution"
        ));
        let out = c_try!(require_out(out_value, FN, "out_value"));
        *out = 0.0;
        *out = c_try!(require_ref(solution, FN, "solution"))
            .inner
            .posterior_variance_factor;
        SidereonStatus::Ok
    })
}

/// Report whether the float solution's posterior variance factor was estimated.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_posterior_variance_factor_estimated(
    solution: *const SidereonPppFloatSolution,
    out_value: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_solution_posterior_variance_factor_estimated";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_value,
            "out_value",
            solution,
            "solution"
        ));
        let out = c_try!(require_out(out_value, FN, "out_value"));
        *out = false;
        *out = c_try!(require_ref(solution, FN, "solution"))
            .inner
            .posterior_variance_factor_estimated;
        SidereonStatus::Ok
    })
}

/// Report whether the fixed solution's posterior variance factor was estimated.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_posterior_variance_factor_estimated(
    solution: *const SidereonPppFixedSolution,
    out_value: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_fixed_solution_posterior_variance_factor_estimated";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_value,
            "out_value",
            solution,
            "solution"
        ));
        let out = c_try!(require_out(out_value, FN, "out_value"));
        *out = false;
        *out = c_try!(require_ref(solution, FN, "solution"))
            .inner
            .posterior_variance_factor_estimated;
        SidereonStatus::Ok
    })
}

/// Compare two opaque PPP float solutions using the core's value equality.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_equal(
    left: *const SidereonPppFloatSolution,
    right: *const SidereonPppFloatSolution,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_solution_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        *out = c_try!(require_ref(left, FN, "left")).inner
            == c_try!(require_ref(right, FN, "right")).inner;
        SidereonStatus::Ok
    })
}

/// Write the fixed solution's posterior variance factor.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_posterior_variance_factor(
    solution: *const SidereonPppFixedSolution,
    out_value: *mut f64,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_fixed_solution_posterior_variance_factor";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_value,
            "out_value",
            solution,
            "solution"
        ));
        let out = c_try!(require_out(out_value, FN, "out_value"));
        *out = 0.0;
        *out = c_try!(require_ref(solution, FN, "solution"))
            .inner
            .posterior_variance_factor;
        SidereonStatus::Ok
    })
}

/// Compare two opaque PPP fixed solutions using the core's value equality.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_equal(
    left: *const SidereonPppFixedSolution,
    right: *const SidereonPppFixedSolution,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_fixed_solution_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        *out = c_try!(require_ref(left, FN, "left")).inner
            == c_try!(require_ref(right, FN, "right")).inner;
        SidereonStatus::Ok
    })
}

/// Clone the complete integer ambiguity-search metadata from a fixed solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_ambiguity_search(
    solution: *const SidereonPppFixedSolution,
    out_search: *mut *mut SidereonPppAmbiguitySearch,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_fixed_solution_ambiguity_search";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_search,
            "out_search",
            solution,
            "solution"
        ));
        let out = c_try!(require_out(out_search, FN, "out_search"));
        *out = ptr::null_mut();
        let solution = c_try!(require_ref(solution, FN, "solution"));
        write_boxed_handle(
            out,
            SidereonPppAmbiguitySearch {
                inner: solution.inner.integer.ambiguity_search.clone(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Compare two ambiguity-search handles by complete core value.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ambiguity_search_equal(
    left: *const SidereonPppAmbiguitySearch,
    right: *const SidereonPppAmbiguitySearch,
    out_equal: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_ambiguity_search_equal";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_equal_overlap(FN, left, right, out_equal));
        let out = c_try!(require_out(out_equal, FN, "out_equal"));
        *out = false;
        *out = c_try!(require_ref(left, FN, "left")).inner
            == c_try!(require_ref(right, FN, "right")).inner;
        SidereonStatus::Ok
    })
}

/// Copy float ambiguities in the exact order supplied to the lattice search.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ambiguity_search_float_cycles(
    search: *const SidereonPppAmbiguitySearch,
    out: *mut SidereonPppFloatAmbiguityCycles,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_ambiguity_search_float_cycles";
    clear_outputs!([out_written, out_required; out => len], [search]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_copy_outputs_overlap_handle(
            FN,
            search,
            "search",
            out,
            out_written,
            out_required
        ));
        c_try!(init_copy_counts(FN, out_written, out_required));
        let search = c_try!(require_ref(search, FN, "search"));
        let mut values = Vec::with_capacity(search.inner.order.len());
        for id in &search.inner.order {
            let Some(value_cycles) = search.inner.float_cycles.get(id) else {
                set_last_error(format!(
                    "{FN}: core ambiguity search omitted float value for {id}"
                ));
                return SidereonStatus::Solve;
            };
            values.push(SidereonPppFloatAmbiguityCycles {
                id: c_try!(ppp_id_checked(FN, "ambiguity_id", id)),
                value_cycles: *value_cycles,
            });
        }
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

unsafe fn ppp_ambiguity_search_matrix(
    fn_name: &str,
    search: *const SidereonPppAmbiguitySearch,
    inverse: bool,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    c_try!(ppp_reject_copy_outputs_overlap_handle(
        fn_name,
        search,
        "search",
        out,
        out_written,
        out_required
    ));
    c_try!(init_copy_counts(fn_name, out_written, out_required));
    let search = c_try!(require_ref(search, fn_name, "search"));
    let matrix = if inverse {
        &search.inner.covariance_inverse_cycles
    } else {
        &search.inner.covariance_cycles
    };
    let dimension = search.inner.order.len();
    if matrix.len() != dimension || matrix.iter().any(|row| row.len() != dimension) {
        set_last_error(format!(
            "{fn_name}: core ambiguity matrix is not {dimension} by {dimension}"
        ));
        return SidereonStatus::Solve;
    }
    let values: Vec<f64> = matrix.iter().flat_map(|row| row.iter().copied()).collect();
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &values,
        out,
        len,
        out_written,
        out_required
    ));
    SidereonStatus::Ok
}

/// Copy the row-major ambiguity covariance matrix in cycles squared. Its
/// dimension is the required count from float_cycles; the output length is n*n.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ambiguity_search_covariance_cycles(
    search: *const SidereonPppAmbiguitySearch,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [search]);
    ffi_boundary(
        "sidereon_ppp_ambiguity_search_covariance_cycles",
        SidereonStatus::Panic,
        || {
            ppp_ambiguity_search_matrix(
                "sidereon_ppp_ambiguity_search_covariance_cycles",
                search,
                false,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Copy the row-major inverse ambiguity covariance matrix in inverse cycles squared.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ambiguity_search_covariance_inverse_cycles(
    search: *const SidereonPppAmbiguitySearch,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    clear_outputs!([out_written, out_required; out => len], [search]);
    ffi_boundary(
        "sidereon_ppp_ambiguity_search_covariance_inverse_cycles",
        SidereonStatus::Panic,
        || {
            ppp_ambiguity_search_matrix(
                "sidereon_ppp_ambiguity_search_covariance_inverse_cycles",
                search,
                true,
                out,
                len,
                out_written,
                out_required,
            )
        },
    )
}

/// Release an ambiguity-search handle. NULL is a no-op.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_ambiguity_search_free(
    search: *mut SidereonPppAmbiguitySearch,
) {
    free_boxed(search);
}

/// Write the float solution's residual decorrelation time in epoch spacings.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_decorrelation_time_epochs(
    solution: *const SidereonPppFloatSolution,
    out_value: *mut f64,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_solution_decorrelation_time_epochs";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(reject_output_overlaps_handle(
            FN,
            out_value,
            "out_value",
            solution,
            "solution"
        ));
        let out = c_try!(require_out(out_value, FN, "out_value"));
        *out = 0.0;
        *out = c_try!(require_ref(solution, FN, "solution"))
            .inner
            .temporal_correlation
            .decorrelation_time_epochs;
        SidereonStatus::Ok
    })
}

unsafe fn ppp_residuals_to_c(
    fn_name: &str,
    values: &[sidereon_core::precise_positioning::FloatResidual],
) -> Result<Vec<SidereonPppFloatResidual>, SidereonStatus> {
    values
        .iter()
        .map(|value| {
            Ok(SidereonPppFloatResidual {
                epoch_index: value.epoch_index,
                satellite_id: ppp_id_checked(fn_name, "satellite_id", &value.satellite_id)?,
                ambiguity_id: ppp_id_checked(fn_name, "ambiguity_id", &value.ambiguity_id)?,
                code_m: value.code_m,
                phase_m: value.phase_m,
                code_weight: value.code_weight,
                phase_weight: value.phase_weight,
            })
        })
        .collect()
}

/// Copy all float residual rows, including code and phase weights.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_residuals(
    solution: *const SidereonPppFloatSolution,
    out: *mut SidereonPppFloatResidual,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_solution_residuals";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_copy_outputs_overlap_handle(
            FN,
            solution,
            "solution",
            out,
            out_written,
            out_required
        ));
        c_try!(init_copy_counts(FN, out_written, out_required));
        let solution = c_try!(require_ref(solution, FN, "solution"));
        let values = c_try!(ppp_residuals_to_c(FN, &solution.inner.residuals_m));
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy all residual rows of a fixed solution, with the weights of code and phase.
///
/// Safety: solution must be a live handle; out must point to len entries or be NULL
/// when len is 0; out_written and out_required must point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_residuals(
    solution: *const SidereonPppFixedSolution,
    out: *mut SidereonPppFloatResidual,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_fixed_solution_residuals";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        let values: Vec<SidereonPppFloatResidual> =
            c_try!(ppp_residuals_to_c(OP, &handle.inner.residuals_m));
        write_list(OP, &values, out, len, out_written, out_required)
    })
}

/// Copy the float solution that a fixed solution started from into a handle of its
/// own. Release it with sidereon_ppp_float_solution_free.
///
/// Safety: solution must be a live handle and out_solution must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_float_solution(
    solution: *const SidereonPppFixedSolution,
    out_solution: *mut *mut SidereonPppFloatSolution,
) -> SidereonStatus {
    const OP: &str = "sidereon_ppp_fixed_solution_float_solution";
    clear_outputs!([out_solution], [solution]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_solution, OP, "out_solution"));
        let handle = c_try!(require_ref(solution, OP, "solution"));
        *out = Box::into_raw(Box::new(SidereonPppFloatSolution {
            inner: handle.inner.float_solution.clone(),
        }));
        SidereonStatus::Ok
    })
}

unsafe fn ppp_residual_ionosphere_to_c(
    fn_name: &str,
    values: &BTreeMap<String, f64>,
) -> Result<Vec<SidereonPppResidualIonosphere>, SidereonStatus> {
    values
        .iter()
        .map(|(id, value_m)| {
            Ok(SidereonPppResidualIonosphere {
                ambiguity_id: ppp_id_checked(fn_name, "ambiguity_id", id)?,
                value_m: *value_m,
            })
        })
        .collect()
}

/// Copy residual-ionosphere estimates from a float solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_float_solution_residual_ionosphere(
    solution: *const SidereonPppFloatSolution,
    out: *mut SidereonPppResidualIonosphere,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_float_solution_residual_ionosphere";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_copy_outputs_overlap_handle(
            FN,
            solution,
            "solution",
            out,
            out_written,
            out_required
        ));
        c_try!(init_copy_counts(FN, out_written, out_required));
        let solution = c_try!(require_ref(solution, FN, "solution"));
        let values = c_try!(ppp_residual_ionosphere_to_c(
            FN,
            &solution.inner.residual_ionosphere_m
        ));
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// Copy residual-ionosphere estimates from a fixed solution.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_fixed_solution_residual_ionosphere(
    solution: *const SidereonPppFixedSolution,
    out: *mut SidereonPppResidualIonosphere,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_fixed_solution_residual_ionosphere";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(ppp_reject_copy_outputs_overlap_handle(
            FN,
            solution,
            "solution",
            out,
            out_written,
            out_required
        ));
        c_try!(init_copy_counts(FN, out_written, out_required));
        let solution = c_try!(require_ref(solution, FN, "solution"));
        let values = c_try!(ppp_residual_ionosphere_to_c(
            FN,
            &solution.inner.residual_ionosphere_m
        ));
        c_try!(copy_prefix_to_c(
            FN,
            "out",
            &values,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

// --- PPP auto-initialization driver (sidereon_core::precise_positioning) ------

/// SPP-seeded auto-initialization policy for the raw-epochs PPP driver, mirroring
/// sidereon_core::precise_positioning::PppAutoInitOptions. Initialize with
/// sidereon_ppp_auto_init_options_init, then override fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppAutoInitOptions {
    /// When true, the explicit position/clock seed below bypasses the SPP/mean
    /// auto-init stages entirely.
    pub has_initial_guess: bool,
    /// Explicit static receiver position seed (ECEF metres), used when
    /// has_initial_guess is true.
    pub initial_guess_position_m: [f64; 3],
    /// Explicit receiver clock seed (metres), duplicated across every epoch.
    pub initial_guess_clock_m: f64,
    /// SPP cold-start guess [x_m, y_m, z_m, b_m] for every per-epoch seed solve.
    /// A stated value is refused when has_initial_guess is true: no seed solve runs.
    pub spp_initial_guess: [f64; 4],
    /// Apply the troposphere correction in the SPP seed solve. The ionosphere is
    /// always off in the seed. True is refused when has_initial_guess is true.
    pub spp_troposphere: bool,
    /// SPP seed surface pressure (hPa). Pressure, temperature and humidity all 0 mean
    /// that no weather is stated, as in SidereonSppInputs.
    pub spp_pressure_hpa: f64,
    /// SPP seed surface temperature (K).
    pub spp_temperature_k: f64,
    /// SPP seed surface relative humidity, fraction in [0, 1].
    pub spp_relative_humidity: f64,
}

/// ABI version for `SidereonPppAutoInitOptionsV2`.
pub const SIDEREON_PPP_AUTO_INIT_OPTIONS_V2_ABI_VERSION: u32 = 1;

/// Every engine option of the PPP auto-initialization. Initialize with
/// sidereon_ppp_auto_init_options_v2_init, then override fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonPppAutoInitOptionsV2 {
    /// sizeof(SidereonPppAutoInitOptionsV2).
    pub struct_size: u32,
    /// SIDEREON_PPP_AUTO_INIT_OPTIONS_V2_ABI_VERSION.
    pub abi_version: u32,
    /// The seed, and the troposphere of the SPP seed solve.
    pub base: SidereonPppAutoInitOptions,
    /// Correct the troposphere in the SPP seed solve, with the weather of the PPP
    /// solve, where the PPP solve models it. True by default. When false,
    /// base.spp_troposphere alone decides.
    pub follow_ppp_troposphere: bool,
    /// Limits each SPP seed solution has to meet, and the coarse search of its
    /// solve. A stated policy is refused when base.has_initial_guess is true.
    pub spp_policy: SidereonSppSolvePolicy,
}

/// Runtime strategy for PPP auto-initialization solves. Values entering from C
/// are validated before they are converted to the engine enum.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPppAutoInitStrategy {
    /// Reference static PPP solve path and the engine default.
    Reference = 0,
    /// Canonical estimation-recipe PPP solve path.
    Canonical = 1,
}

/// Write the engine's default PPP auto-init strategy (Reference).
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_auto_init_strategy_default(
    out_strategy: *mut SidereonPppAutoInitStrategy,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_auto_init_strategy_default";
    clear_outputs!([out_strategy], []);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_strategy, FN, "out_strategy"));
        *out = match PppAutoInitStrategy::default() {
            PppAutoInitStrategy::Reference => SidereonPppAutoInitStrategy::Reference,
            PppAutoInitStrategy::Canonical => SidereonPppAutoInitStrategy::Canonical,
        };
        SidereonStatus::Ok
    })
}

pub(crate) fn ppp_auto_init_strategy_from_c(
    fn_name: &str,
    value: u32,
) -> Result<PppAutoInitStrategy, SidereonStatus> {
    match value {
        0 => Ok(PppAutoInitStrategy::Reference),
        1 => Ok(PppAutoInitStrategy::Canonical),
        _ => {
            set_last_error(format!(
                "{fn_name}: strategy must be a SidereonPppAutoInitStrategy value, got {value}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

/// Initialize SidereonPppAutoInitOptions with the engine defaults (no explicit
/// guess, an all-zero SPP cold start, no troposphere of its own, standard surface
/// meteorology). The seed solve follows the troposphere of the PPP solve;
/// SidereonPppAutoInitOptionsV2 can switch that off.
///
/// Safety: options must point to a writable SidereonPppAutoInitOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_auto_init_options_init(
    options: *mut SidereonPppAutoInitOptions,
) -> SidereonStatus {
    ffi_boundary(
        "sidereon_ppp_auto_init_options_init",
        SidereonStatus::Panic,
        || {
            let options = c_try!(require_out(
                options,
                "sidereon_ppp_auto_init_options_init",
                "options"
            ));
            *options = default_ppp_auto_init_options();
            SidereonStatus::Ok
        },
    )
}

fn default_ppp_auto_init_options() -> SidereonPppAutoInitOptions {
    let defaults = PppAutoInitOptions::default();
    SidereonPppAutoInitOptions {
        has_initial_guess: defaults.initial_guess.is_some(),
        initial_guess_position_m: defaults.initial_guess.map_or([0.0; 3], |g| g.position_m),
        initial_guess_clock_m: defaults.initial_guess.map_or(0.0, |g| g.clock_m),
        spp_initial_guess: defaults.spp_initial_guess,
        spp_troposphere: defaults.spp_troposphere,
        spp_pressure_hpa: defaults.spp_met.pressure_hpa,
        spp_temperature_k: defaults.spp_met.temperature_k,
        spp_relative_humidity: defaults.spp_met.relative_humidity,
    }
}

/// Initialize SidereonPppAutoInitOptionsV2 with the engine defaults: those of
/// sidereon_ppp_auto_init_options_init, a seed that follows the troposphere of the
/// PPP solve, and the default limits of a receiver solve.
///
/// Safety: options must point to a writable SidereonPppAutoInitOptionsV2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ppp_auto_init_options_v2_init(
    options: *mut SidereonPppAutoInitOptionsV2,
) -> SidereonStatus {
    const FN: &str = "sidereon_ppp_auto_init_options_v2_init";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(options, FN, "options")).write(SidereonPppAutoInitOptionsV2 {
            struct_size: std::mem::size_of::<SidereonPppAutoInitOptionsV2>() as u32,
            abi_version: SIDEREON_PPP_AUTO_INIT_OPTIONS_V2_ABI_VERSION,
            base: default_ppp_auto_init_options(),
            follow_ppp_troposphere: PppAutoInitOptions::default().follow_ppp_troposphere,
            spp_policy: default_solve_policy(),
        });
        SidereonStatus::Ok
    })
}

fn ppp_float_solve_options_to_c(
    options: &sidereon_core::precise_positioning::FloatSolveOptions,
) -> SidereonPppFloatOptions {
    SidereonPppFloatOptions {
        max_iterations: options.max_iterations,
        position_tolerance_m: options.position_tolerance_m,
        clock_tolerance_m: options.clock_tolerance_m,
        ambiguity_tolerance_m: options.ambiguity_tolerance_m,
        ztd_tolerance_m: options.ztd_tolerance_m,
    }
}

pub(crate) fn ppp_ssr_bias_exclusion_to_c(
    fn_name: &str,
    value: &sidereon_core::precise_positioning::SsrBiasExclusion,
) -> Result<SidereonPppSsrBiasExclusion, SidereonStatus> {
    Ok(SidereonPppSsrBiasExclusion {
        epoch_index: value.epoch_index,
        satellite_id: ppp_id_checked(fn_name, "satellite_id", &value.satellite_id)?,
        ambiguity_id: ppp_id_checked(fn_name, "ambiguity_id", &value.ambiguity_id)?,
        code_bias_missing: value.code_bias_missing,
        phase_bias_missing: value.phase_bias_missing,
        transmit_time_failure: ssr_transmit_time_failure_to_c(value.transmit_time_failure.as_ref()),
        application: value
            .application
            .as_ref()
            .map_or_else(empty_ssr_application, ssr_application_to_c),
    })
}

pub(crate) fn ppp_id_checked(
    fn_name: &str,
    field: &str,
    id: &str,
) -> Result<SidereonPppId, SidereonStatus> {
    if id.len() > MAX_PPP_ID_BYTES {
        set_last_error(format!(
            "{fn_name}: {field} is {} bytes; maximum PPP id length is {MAX_PPP_ID_BYTES} bytes",
            id.len()
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(ppp_id_token(id))
}

fn ppp_unplaced_observations_to_c(
    fn_name: &str,
    values: &[sidereon_core::precise_positioning::UnplacedObservation],
) -> Result<Vec<SidereonPppUnplacedObservation>, SidereonStatus> {
    use sidereon_core::precise_positioning::UnplacedObservationReason as Reason;
    values
        .iter()
        .map(|value| {
            let (reason, unknown_variant) = match value.reason {
                Reason::CodeNotPositive => (
                    SidereonPppUnplacedObservationReason::CodeNotPositive,
                    [0; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
                ),
                Reason::SsrCorrectionExceedsLimit(_) => (
                    SidereonPppUnplacedObservationReason::SsrCorrectionExceedsLimit,
                    [0; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
                ),
                other => (
                    SidereonPppUnplacedObservationReason::Unknown,
                    unknown_variant_name(&other),
                ),
            };
            Ok(SidereonPppUnplacedObservation {
                epoch_index: value.epoch_index,
                satellite_id: ppp_id_checked(fn_name, "satellite_id", &value.satellite_id)?,
                ambiguity_id: ppp_id_checked(fn_name, "ambiguity_id", &value.ambiguity_id)?,
                reason,
                unknown_variant,
            })
        })
        .collect()
}

pub(crate) fn ppp_unplaced_observations_v2_to_c(
    fn_name: &str,
    values: &[sidereon_core::precise_positioning::UnplacedObservation],
) -> Result<Vec<SidereonPppUnplacedObservationV2>, SidereonStatus> {
    use sidereon_core::precise_positioning::UnplacedObservationReason as Reason;
    values
        .iter()
        .map(|value| {
            let (reason, unknown_variant, size) = match value.reason {
                Reason::CodeNotPositive => (
                    SidereonPppUnplacedObservationReason::CodeNotPositive,
                    [0; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
                    None,
                ),
                Reason::SsrCorrectionExceedsLimit(size) => (
                    SidereonPppUnplacedObservationReason::SsrCorrectionExceedsLimit,
                    [0; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
                    Some(size),
                ),
                other => (
                    SidereonPppUnplacedObservationReason::Unknown,
                    unknown_variant_name(&other),
                    None,
                ),
            };
            Ok(SidereonPppUnplacedObservationV2 {
                epoch_index: value.epoch_index,
                satellite_id: ppp_id_checked(fn_name, "satellite_id", &value.satellite_id)?,
                ambiguity_id: ppp_id_checked(fn_name, "ambiguity_id", &value.ambiguity_id)?,
                reason,
                unknown_variant,
                has_size: size.is_some(),
                orbit_m: size.map_or(0.0, |value| value.orbit_m),
                clock_m: size.map_or(0.0, |value| value.clock_m),
            })
        })
        .collect()
}

fn ppp_epoch_observations_to_c(
    fn_name: &str,
    values: &[(usize, String)],
) -> Result<Vec<SidereonPppEpochObservation>, SidereonStatus> {
    values
        .iter()
        .map(|(epoch_index, id)| {
            Ok(SidereonPppEpochObservation {
                epoch_index: *epoch_index,
                ambiguity_id: ppp_id_checked(fn_name, "ambiguity_id", id)?,
            })
        })
        .collect()
}

fn ppp_float_metadata(solution: &PppFloatSolutionInner) -> SidereonPppFloatMetadata {
    SidereonPppFloatMetadata {
        iterations: solution.iterations,
        converged: solution.converged,
        status: ppp_solve_status_to_c(solution.status),
        has_ztd_residual_m: solution.ztd_residual_m.is_some(),
        ztd_residual_m: solution.ztd_residual_m.unwrap_or(0.0),
        code_rms_m: solution.code_rms_m,
        phase_rms_m: solution.phase_rms_m,
        weighted_rms_m: solution.weighted_rms_m,
        ambiguity_count: solution.ambiguities_m.len(),
        residual_count: solution.residuals_m.len(),
        used_sat_count: solution.used_sats.len(),
        solved_epoch_count: solution.solved_epoch_indices.len(),
        ssr_bias_exclusion_count: solution.ssr_bias_exclusions.len(),
        unplaced_observation_count: solution.unplaced_observations.len(),
        residual_screen: solution.residual_screen,
        residual_screen_removal_count: solution.residual_screen_removals.len(),
        solve_options: ppp_float_solve_options_to_c(&solution.solve_options),
    }
}

fn empty_position_covariance() -> SidereonPositionCovariance {
    SidereonPositionCovariance {
        ecef_m2: [0.0; 9],
        enu_m2: [0.0; 9],
    }
}

fn position_covariance_to_c(
    covariance: &sidereon_core::geometry::PositionCovariance,
) -> SidereonPositionCovariance {
    SidereonPositionCovariance {
        ecef_m2: flatten_mat3(covariance.ecef_m2),
        enu_m2: flatten_mat3(covariance.enu_m2),
    }
}

fn empty_ppp_position_covariances() -> SidereonPppPositionCovariances {
    SidereonPppPositionCovariances {
        posterior: empty_position_covariance(),
        formal: empty_position_covariance(),
        temporal: empty_position_covariance(),
        posterior_scale_factor: 0.0,
        temporal_scale_factor: 0.0,
    }
}

fn ppp_float_position_covariances(
    solution: &PppFloatSolutionInner,
) -> SidereonPppPositionCovariances {
    SidereonPppPositionCovariances {
        posterior: position_covariance_to_c(&solution.position_covariance),
        formal: position_covariance_to_c(&solution.formal_position_covariance),
        temporal: position_covariance_to_c(&solution.temporal_position_covariance),
        posterior_scale_factor: solution.position_covariance_scale_factor,
        temporal_scale_factor: solution.temporal_position_covariance_scale_factor,
    }
}

fn ppp_fixed_position_covariances(
    solution: &PppFixedSolutionInner,
) -> SidereonPppPositionCovariances {
    SidereonPppPositionCovariances {
        posterior: position_covariance_to_c(&solution.position_covariance),
        formal: position_covariance_to_c(&solution.formal_position_covariance),
        temporal: position_covariance_to_c(&solution.temporal_position_covariance),
        posterior_scale_factor: solution.position_covariance_scale_factor,
        temporal_scale_factor: solution.temporal_position_covariance_scale_factor,
    }
}

fn empty_ppp_temporal_correlation() -> SidereonPppTemporalCorrelation {
    SidereonPppTemporalCorrelation {
        has_lag1_autocorrelation: false,
        lag1_autocorrelation: 0.0,
        has_decorrelation_time_s: false,
        decorrelation_time_s: 0.0,
        nominal_sample_count: 0,
        effective_sample_count: 0.0,
        variance_inflation_factor: 0.0,
        arcs_used: 0,
    }
}

fn ppp_temporal_correlation_to_c(
    temporal: &sidereon_core::precise_positioning::TemporalCorrelationSummary,
) -> SidereonPppTemporalCorrelation {
    SidereonPppTemporalCorrelation {
        has_lag1_autocorrelation: true,
        lag1_autocorrelation: temporal.lag1_autocorrelation,
        has_decorrelation_time_s: temporal.decorrelation_time_s.is_some(),
        decorrelation_time_s: temporal.decorrelation_time_s.unwrap_or(0.0),
        nominal_sample_count: temporal.nominal_sample_count,
        effective_sample_count: temporal.effective_sample_count,
        variance_inflation_factor: temporal.variance_inflation_factor,
        arcs_used: temporal.arcs_used,
    }
}

fn empty_ppp_tropo_gradient() -> SidereonPppTropoGradientEstimate {
    SidereonPppTropoGradientEstimate {
        has_gradient: false,
        north_m: 0.0,
        east_m: 0.0,
        has_covariance_m2: false,
        covariance_m2: [0.0; 4],
        has_formal_covariance_m2: false,
        formal_covariance_m2: [0.0; 4],
    }
}

fn flatten_mat2(matrix: [[f64; 2]; 2]) -> [f64; 4] {
    [matrix[0][0], matrix[0][1], matrix[1][0], matrix[1][1]]
}

fn ppp_tropo_gradient_to_c(
    north_m: Option<f64>,
    east_m: Option<f64>,
    covariance_m2: Option<[[f64; 2]; 2]>,
    formal_covariance_m2: Option<[[f64; 2]; 2]>,
) -> SidereonPppTropoGradientEstimate {
    SidereonPppTropoGradientEstimate {
        has_gradient: north_m.is_some() && east_m.is_some(),
        north_m: north_m.unwrap_or(0.0),
        east_m: east_m.unwrap_or(0.0),
        has_covariance_m2: covariance_m2.is_some(),
        covariance_m2: covariance_m2.map(flatten_mat2).unwrap_or([0.0; 4]),
        has_formal_covariance_m2: formal_covariance_m2.is_some(),
        formal_covariance_m2: formal_covariance_m2.map(flatten_mat2).unwrap_or([0.0; 4]),
    }
}

fn ppp_fixed_metadata(solution: &PppFixedSolutionInner) -> SidereonPppFixedMetadata {
    SidereonPppFixedMetadata {
        iterations: solution.iterations,
        converged: solution.converged,
        status: ppp_solve_status_to_c(solution.status),
        has_ztd_residual_m: solution.ztd_residual_m.is_some(),
        ztd_residual_m: solution.ztd_residual_m.unwrap_or(0.0),
        code_rms_m: solution.code_rms_m,
        phase_rms_m: solution.phase_rms_m,
        weighted_rms_m: solution.weighted_rms_m,
        fixed_ambiguity_count: solution.fixed_ambiguities_cycles.len(),
        residual_count: solution.residuals_m.len(),
        used_sat_count: solution.used_sats.len(),
        integer_status: ppp_integer_status_to_c(solution.integer.integer_status),
        integer_ratio: solution.integer.integer_ratio,
        integer_best_score: solution.integer.integer_best_score,
        has_integer_second_best_score: solution.integer.integer_second_best_score.is_some(),
        integer_second_best_score: solution.integer.integer_second_best_score.unwrap_or(0.0),
        integer_candidates: solution.integer.integer_candidates,
        solved_epoch_count: solution.solved_epoch_indices.len(),
        ssr_bias_exclusion_count: solution.ssr_bias_exclusions.len(),
        unplaced_observation_count: solution.unplaced_observations.len(),
    }
}

fn ppp_ambiguities_to_c(values: &BTreeMap<String, f64>) -> Vec<SidereonPppAmbiguity> {
    values
        .iter()
        .map(|(id, value_m)| SidereonPppAmbiguity {
            id: ppp_id_token(id),
            value_m: *value_m,
        })
        .collect()
}

fn ppp_fixed_ambiguities_to_c(
    fn_name: &str,
    solution: &PppFixedSolutionInner,
) -> Result<Vec<SidereonPppFixedAmbiguity>, SidereonStatus> {
    ppp_fixed_ambiguity_rows_to_c(
        fn_name,
        &solution.fixed_ambiguities_cycles,
        &solution.fixed_ambiguities_m,
    )
}

fn ppp_used_satellite_tokens(
    fn_name: &str,
    values: &[String],
) -> Result<Vec<SidereonSatelliteToken>, SidereonStatus> {
    validate_element_count::<SidereonSatelliteToken>(fn_name, "used_sats", values.len())?;
    let mut out = Vec::with_capacity(values.len());
    for (idx, sat) in values.iter().enumerate() {
        if sat.len() > MAX_SATELLITE_TOKEN_BYTES {
            set_last_error(format!(
                "{fn_name}: used_sats[{idx}] is {} bytes; use the SidereonPppId accessor for PPP ids longer than {MAX_SATELLITE_TOKEN_BYTES} bytes",
                sat.len()
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
        out.push(satellite_token_from_text(sat));
    }
    Ok(out)
}

fn ppp_used_id_tokens(
    fn_name: &str,
    values: &[String],
) -> Result<Vec<SidereonPppId>, SidereonStatus> {
    validate_element_count::<SidereonPppId>(fn_name, "used_sats", values.len())?;
    let mut out = Vec::with_capacity(values.len());
    for (idx, id) in values.iter().enumerate() {
        if id.len() > MAX_PPP_ID_BYTES {
            set_last_error(format!(
                "{fn_name}: used_sats[{idx}] is {} bytes; maximum PPP id length is {MAX_PPP_ID_BYTES} bytes",
                id.len()
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
        out.push(ppp_id_token(id));
    }
    Ok(out)
}

pub(crate) fn default_ppp_measurement_weights() -> SidereonPppMeasurementWeights {
    SidereonPppMeasurementWeights {
        code: 1.0,
        phase: 100.0,
        elevation_weighting: false,
    }
}

pub(crate) fn default_ppp_troposphere_options() -> SidereonPppTroposphereOptions {
    let met = PppTroposphereOptionsInner::disabled().met;
    SidereonPppTroposphereOptions {
        enabled: false,
        estimate_ztd: false,
        estimate_tropo_gradients: false,
        pressure_hpa: met.pressure_hpa,
        temperature_k: met.temperature_k,
        relative_humidity: met.relative_humidity,
        mapping: SidereonPppTropoMapping::Niell as u32,
        vmf_sample_count: 0,
        vmf_samples: [SidereonPppVmfSiteSample {
            mjd: 0.0,
            ah: 0.0,
            aw: 0.0,
        }; SIDEREON_PPP_VMF_SITE_MAX_SAMPLES],
    }
}

pub(crate) fn default_ppp_float_options() -> SidereonPppFloatOptions {
    SidereonPppFloatOptions {
        max_iterations: ppp_defaults::MAX_ITERATIONS,
        position_tolerance_m: ppp_defaults::POSITION_TOLERANCE_M,
        clock_tolerance_m: ppp_defaults::CLOCK_TOLERANCE_M,
        ambiguity_tolerance_m: ppp_defaults::AMBIGUITY_TOLERANCE_M,
        ztd_tolerance_m: ppp_defaults::ZTD_TOLERANCE_M,
    }
}

pub(crate) fn default_ppp_range_corrections() -> SidereonPppRangeCorrections {
    SidereonPppRangeCorrections {
        receiver_antenna: ptr::null(),
        sat_clock_relativity: false,
        satellite_clock_records: ptr::null(),
        satellite_clock_record_count: 0,
        solid_earth_tide: false,
        phase_windup: false,
        satellite_antenna: false,
    }
}

pub(crate) fn default_ppp_fixed_ambiguity_options() -> SidereonPppFixedAmbiguityOptions {
    SidereonPppFixedAmbiguityOptions {
        wavelengths_m: ptr::null(),
        wavelength_count: 0,
        offsets_m: ptr::null(),
        offset_count: 0,
        ratio_threshold: ppp_defaults::RATIO_THRESHOLD,
    }
}

impl SidereonCivilDateTime {
    pub(crate) fn to_core(self) -> CivilDateTime {
        CivilDateTime {
            year: self.year,
            month: self.month,
            day: self.day,
            hour: self.hour,
            minute: self.minute,
            second: self.second,
        }
    }
}

unsafe fn ppp_corr_epochs_from_c(
    fn_name: &str,
    epochs: *const SidereonPppCorrectionEpoch,
    count: usize,
) -> Result<Vec<PppCorrectionEpoch>, SidereonStatus> {
    let rows = require_slice(epochs, count, fn_name, "epochs")?;
    let mut out = Vec::with_capacity(count);
    for row in rows {
        let observations =
            ppp_corr_observations_from_c(fn_name, row.observations, row.observation_count)?;
        out.push(PppCorrectionEpoch {
            epoch: row.epoch.to_core(),
            t_rx_j2000_s: row.t_rx_j2000_s,
            observations,
        });
    }
    Ok(out)
}

unsafe fn ppp_corrections_options_from_c(
    fn_name: &str,
    options: &SidereonPppCorrectionsOptions,
) -> Result<PppCorrectionsOptions, SidereonStatus> {
    let pole_tide = options
        .has_pole_tide
        .then(|| PppPoleTideOptions::new(options.pole_tide.xp_arcsec, options.pole_tide.yp_arcsec));
    let ocean_loading = options.has_ocean_loading.then_some(PppOceanLoadingBlq {
        amplitude_m: options.ocean_loading.amplitude_m,
        phase_deg: options.ocean_loading.phase_deg,
    });
    let satellite_antenna = if options.has_satellite_antenna {
        Some(ppp_satellite_antenna_options_from_c(
            fn_name,
            options.satellite_antenna,
        )?)
    } else {
        None
    };
    let code_bias = if options.has_code_bias {
        let bias_set = require_ref(options.code_bias, fn_name, "code_bias")?;
        let clock_reference = if options.has_code_bias_clock_reference {
            Some(ClockReferenceObservables {
                per_system: ppp_code_bias_system_pairs_from_c(
                    fn_name,
                    "code_bias_clock_reference_pairs",
                    options.code_bias_clock_reference_pairs,
                    options.code_bias_clock_reference_pair_count,
                )?,
            })
        } else {
            None
        };
        let code_bias_opts = PppCodeBiasOptions::new(bias_set.inner.clone())
            .with_used_observables_per_sat(ppp_code_bias_satellite_pairs_from_c(
                fn_name,
                options.code_bias_satellite_pairs,
                options.code_bias_satellite_pair_count,
            )?)
            .with_used_observables_default(ppp_code_bias_system_pairs_from_c(
                fn_name,
                "code_bias_system_pairs",
                options.code_bias_system_pairs,
                options.code_bias_system_pair_count,
            )?)
            .with_clock_reference(clock_reference);
        Some(code_bias_opts)
    } else {
        None
    };
    Ok(PppCorrectionsOptions::new()
        .with_solid_earth_tide(options.solid_earth_tide)
        .with_pole_tide(pole_tide)
        .with_ocean_loading(ocean_loading)
        .with_phase_windup(options.phase_windup)
        .with_satellite_antenna(satellite_antenna)
        .with_code_bias(code_bias))
}

unsafe fn ppp_corrections_emit_vector(
    fn_name: &str,
    table: &[sidereon_core::ppp_corrections::EpochVectorCorrection],
    out: *mut SidereonEpochVectorCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    c_try!(init_copy_counts(fn_name, out_written, out_required));
    let mapped: Vec<SidereonEpochVectorCorrection> = table
        .iter()
        .map(|c| SidereonEpochVectorCorrection {
            epoch_index: c.epoch_index,
            vector_m: c.vector_m,
        })
        .collect();
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &mapped,
        out,
        len,
        out_written,
        out_required
    ));
    SidereonStatus::Ok
}

unsafe fn ppp_corrections_emit_scalar(
    fn_name: &str,
    table: &[sidereon_core::ppp_corrections::SatScalarCorrection],
    out: *mut SidereonSatScalarCorrection,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    c_try!(init_copy_counts(fn_name, out_written, out_required));
    let mapped: Vec<SidereonSatScalarCorrection> = table
        .iter()
        .map(|c| {
            let mut sat_id = [0 as c_char; 17];
            write_sat_token_buf(&mut sat_id, &c.sat);
            SidereonSatScalarCorrection {
                sat_id,
                epoch_index: c.epoch_index,
                value_m: c.value_m,
            }
        })
        .collect();
    c_try!(copy_prefix_to_c(
        fn_name,
        "out",
        &mapped,
        out,
        len,
        out_written,
        out_required
    ));
    SidereonStatus::Ok
}

fn ppp_solve_status_to_c(status: PppFloatStatus) -> SidereonPppSolveStatus {
    match status {
        PppFloatStatus::StateTolerance => SidereonPppSolveStatus::StateTolerance,
        PppFloatStatus::MaxIterations => SidereonPppSolveStatus::MaxIterations,
    }
}

fn ppp_integer_status_to_c(status: PppIntegerStatusInner) -> SidereonPppIntegerStatus {
    match status {
        PppIntegerStatusInner::Fixed => SidereonPppIntegerStatus::Fixed,
        PppIntegerStatusInner::NotFixed => SidereonPppIntegerStatus::NotFixed,
    }
}

fn write_sat_token_buf(buf: &mut [c_char; 17], sat: &GnssSatelliteId) {
    let s = sat.to_string();
    let bytes = s.as_bytes();
    let n = bytes.len().min(SATELLITE_TOKEN_C_BYTES - 1);
    for slot in buf.iter_mut() {
        *slot = 0;
    }
    for (slot, b) in buf.iter_mut().zip(bytes.iter().take(n)) {
        *slot = *b as c_char;
    }
    buf[n] = 0;
}

unsafe fn ppp_corr_observations_from_c(
    fn_name: &str,
    obs: *const SidereonPppCorrectionObservation,
    count: usize,
) -> Result<Vec<PppCorrectionObservation>, SidereonStatus> {
    let rows = require_slice(obs, count, fn_name, "observations")?;
    let mut out = Vec::with_capacity(count);
    for row in rows {
        let sat = parse_satellite_token(fn_name, row.sat_id)?;
        out.push(PppCorrectionObservation {
            sat,
            freq1_hz: row.freq1_hz,
            freq2_hz: row.freq2_hz,
            glonass_channel: row.has_glonass_channel.then_some(row.glonass_channel),
        });
    }
    Ok(out)
}

unsafe fn ppp_satellite_antenna_options_from_c(
    fn_name: &str,
    options: *const SidereonSatelliteAntennaOptions,
) -> Result<PppSatelliteAntennaOptions, SidereonStatus> {
    let options = require_ref(options, fn_name, "satellite_antenna")?;
    Ok(PppSatelliteAntennaOptions::new(
        parse_bounded_c_string(
            fn_name,
            "satellite_antenna.freq1_label",
            options.freq1_label,
            MAX_PPP_SAT_ANTENNA_LABEL_BYTES,
        )?,
        options.freq1_hz,
        parse_bounded_c_string(
            fn_name,
            "satellite_antenna.freq2_label",
            options.freq2_label,
            MAX_PPP_SAT_ANTENNA_LABEL_BYTES,
        )?,
        options.freq2_hz,
        ppp_satellite_antennas_from_c(fn_name, options.antennas, options.antenna_count)?,
    ))
}

unsafe fn ppp_code_bias_system_pairs_from_c(
    fn_name: &str,
    arg_name: &str,
    pairs: *const SidereonPppCodeBiasSystemPair,
    count: usize,
) -> Result<BTreeMap<GnssSystem, (String, String)>, SidereonStatus> {
    let rows = require_slice(pairs, count, fn_name, arg_name)?;
    let mut out = BTreeMap::new();
    for (idx, row) in rows.iter().enumerate() {
        let system =
            gnss_system_from_c_code(fn_name, &format!("{arg_name}[{idx}].system"), row.system)?;
        let obs1 = parse_bounded_c_string(
            fn_name,
            &format!("{arg_name}[{idx}].obs1"),
            row.obs1,
            MAX_BIAS_OBS_BYTES,
        )?;
        let obs2 = parse_bounded_c_string(
            fn_name,
            &format!("{arg_name}[{idx}].obs2"),
            row.obs2,
            MAX_BIAS_OBS_BYTES,
        )?;
        if out.insert(system, (obs1, obs2)).is_some() {
            set_last_error(format!(
                "{fn_name}: duplicate {arg_name} system at index {idx}"
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
    }
    Ok(out)
}

unsafe fn ppp_code_bias_satellite_pairs_from_c(
    fn_name: &str,
    pairs: *const SidereonPppCodeBiasSatellitePair,
    count: usize,
) -> Result<BTreeMap<GnssSatelliteId, (String, String)>, SidereonStatus> {
    let rows = require_slice(pairs, count, fn_name, "code_bias_satellite_pairs")?;
    let mut out = BTreeMap::new();
    for (idx, row) in rows.iter().enumerate() {
        let sat = parse_satellite_token(fn_name, row.sat_id)?;
        let obs1 = parse_bounded_c_string(
            fn_name,
            &format!("code_bias_satellite_pairs[{idx}].obs1"),
            row.obs1,
            MAX_BIAS_OBS_BYTES,
        )?;
        let obs2 = parse_bounded_c_string(
            fn_name,
            &format!("code_bias_satellite_pairs[{idx}].obs2"),
            row.obs2,
            MAX_BIAS_OBS_BYTES,
        )?;
        if out.insert(sat, (obs1, obs2)).is_some() {
            set_last_error(format!(
                "{fn_name}: duplicate code_bias_satellite_pairs satellite at index {idx}"
            ));
            return Err(SidereonStatus::InvalidArgument);
        }
    }
    Ok(out)
}

fn ssr_source_code(source: sidereon_core::ssr::SsrSource) -> u32 {
    match source {
        sidereon_core::ssr::SsrSource::RtcmSsr => 0,
        sidereon_core::ssr::SsrSource::GalileoHas => 1,
        sidereon_core::ssr::SsrSource::IgsSsr => 2,
    }
}

pub(crate) fn ssr_solution_id_to_c(
    solution: &sidereon_core::ssr::SsrSolution,
) -> SidereonSsrSolutionId {
    SidereonSsrSolutionId {
        source: ssr_source_code(solution.source),
        provider_id: solution.provider_id,
        solution_id: solution.solution_id,
    }
}

pub(crate) fn empty_ssr_solution_id() -> SidereonSsrSolutionId {
    SidereonSsrSolutionId {
        source: 0,
        provider_id: 0,
        solution_id: 0,
    }
}

pub(crate) fn signal_code_text(code: sidereon_core::ssr::SignalCode) -> [c_char; 3] {
    [code.band() as c_char, code.attribute() as c_char, 0]
}

pub(crate) fn empty_ssr_signal_key() -> SidereonSsrSignalKey {
    SidereonSsrSignalKey {
        is_physical: false,
        system: 0,
        code: [0; 3],
        source: 0,
        index: 0,
    }
}

fn gnss_signal_to_c(signal: sidereon_core::ssr::GnssSignal) -> SidereonSsrSignalKey {
    SidereonSsrSignalKey {
        is_physical: true,
        system: gnss_system_to_c(signal.system()) as u32,
        code: signal_code_text(signal.code()),
        ..empty_ssr_signal_key()
    }
}

pub(crate) fn raw_signal_to_c(signal: sidereon_core::ssr::SsrRawSignal) -> SidereonSsrSignalKey {
    SidereonSsrSignalKey {
        is_physical: false,
        system: gnss_system_to_c(signal.system()) as u32,
        source: ssr_source_code(signal.source()),
        index: signal.index(),
        ..empty_ssr_signal_key()
    }
}

pub(crate) fn ssr_signal_key_to_c(key: sidereon_core::ssr::SsrSignalKey) -> SidereonSsrSignalKey {
    match key {
        sidereon_core::ssr::SsrSignalKey::Physical(signal) => gnss_signal_to_c(signal),
        sidereon_core::ssr::SsrSignalKey::Unknown(raw) => raw_signal_to_c(raw),
    }
}

fn ssr_bias_status_to_c(
    status: sidereon_core::ssr::SsrBiasStatus,
    unknown: &mut [c_char; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
) -> u32 {
    use sidereon_core::ssr::SsrBiasStatus as S;
    let code = match status {
        S::Available => SidereonSsrBiasStatus::Available,
        S::Missing => SidereonSsrBiasStatus::Missing,
        S::Unavailable => SidereonSsrBiasStatus::Unavailable,
        S::NotYetValid => SidereonSsrBiasStatus::NotYetValid,
        S::Expired => SidereonSsrBiasStatus::Expired,
        S::Excluded => SidereonSsrBiasStatus::Excluded,
        S::InvalidEpoch => SidereonSsrBiasStatus::InvalidEpoch,
        S::PhaseDiscontinuityNeedsReset => SidereonSsrBiasStatus::PhaseDiscontinuityNeedsReset,
        S::UnknownSignal => SidereonSsrBiasStatus::UnknownSignal,
        #[allow(unreachable_patterns)]
        other => {
            note_unknown_variant(unknown, 999, 999, &other);
            SidereonSsrBiasStatus::Unknown
        }
    };
    code as u32
}

fn ssr_transmit_time_failure_to_c(
    failure: Option<&sidereon_core::precise_positioning::SsrTransmitTimeFailure>,
) -> SidereonPppTransmitTimeFailure {
    use sidereon_core::precise_positioning::SsrTransmitTimeFailure as F;
    let mut out = SidereonPppTransmitTimeFailure {
        kind: SidereonPppTransmitTimeFailureKind::None as u32,
        has_transmit_time: false,
        transmit_time_j2000_s: f64::NAN,
        has_applied: false,
        applied: empty_ssr_solution_id(),
        has_signal: false,
        signal: empty_ssr_signal_key(),
        bias_status: 0,
        unknown_variant: [0; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
    };
    let Some(failure) = failure else {
        return out;
    };
    let kind = match failure {
        F::SourceWithoutSsrCorrections => {
            SidereonPppTransmitTimeFailureKind::SourceWithoutSsrCorrections
        }
        F::TransmitTimeUnavailable => SidereonPppTransmitTimeFailureKind::TransmitTimeUnavailable,
        F::OrbitClockSolution {
            transmit_time_j2000_s,
            applied,
        } => {
            out.has_transmit_time = true;
            out.transmit_time_j2000_s = *transmit_time_j2000_s;
            out.has_applied = applied.is_some();
            out.applied = applied
                .as_ref()
                .map_or_else(empty_ssr_solution_id, ssr_solution_id_to_c);
            SidereonPppTransmitTimeFailureKind::OrbitClockSolution
        }
        F::BiasRecord {
            transmit_time_j2000_s,
            signal,
            status,
        } => {
            out.has_transmit_time = true;
            out.transmit_time_j2000_s = *transmit_time_j2000_s;
            out.has_signal = true;
            out.signal = ssr_signal_key_to_c(*signal);
            out.bias_status = ssr_bias_status_to_c(*status, &mut out.unknown_variant);
            SidereonPppTransmitTimeFailureKind::BiasRecord
        }
        F::Source {
            transmit_time_j2000_s,
            ..
        } => {
            out.has_transmit_time = true;
            out.transmit_time_j2000_s = *transmit_time_j2000_s;
            SidereonPppTransmitTimeFailureKind::Source
        }
        #[allow(unreachable_patterns)]
        other => {
            out.unknown_variant = unknown_variant_name(other);
            SidereonPppTransmitTimeFailureKind::Unknown
        }
    };
    out.kind = kind as u32;
    out
}

fn if_combination_status_to_c(
    status: &sidereon_core::precise_positioning::SsrIfCombinationStatus,
    ut1: &mut u32,
    unknown: &mut [c_char; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
) -> u32 {
    use sidereon_core::precise_positioning::SsrIfCombinationStatus as S;
    use SidereonPppSsrIfCombinationStatus as C;
    let code = match status {
        S::Applied => C::Applied,
        S::OptedOut => C::OptedOut,
        S::SignalUnavailable => C::SignalUnavailable,
        S::InvalidFrequencies => C::InvalidFrequencies,
        S::ObservationSignalsUnknown => C::ObservationSignalsUnknown,
        S::CarrierUnresolved => C::CarrierUnresolved,
        S::ObservationFrequencyMismatch => C::ObservationFrequencyMismatch,
        S::IncompatibleSourceOrSolution => C::IncompatibleSourceOrSolution,
        S::IncompatibleIod => C::IncompatibleIod,
        S::OrbitClockSolutionUnavailable => C::OrbitClockSolutionUnavailable,
        S::OrbitClockSolutionMismatch => C::OrbitClockSolutionMismatch,
        S::SatelliteExcluded => C::SatelliteExcluded,
        S::TransmitTimeUnavailable => C::TransmitTimeUnavailable,
        S::PhaseDiscontinuityNeedsReset => C::PhaseDiscontinuityNeedsReset,
        S::Ut1OutsideCoverage(reason) => {
            *ut1 = SidereonUt1Degradation::from_core(Some(*reason)) as u32;
            C::Ut1OutsideCoverage
        }
        #[allow(unreachable_patterns)]
        other => {
            note_unknown_variant(unknown, 999, 999, other);
            C::Unknown
        }
    };
    code as u32
}

fn empty_ssr_signal_report() -> SidereonPppSsrSignalReport {
    SidereonPppSsrSignalReport {
        present: false,
        signal: empty_ssr_signal_key(),
        status: 0,
        has_source_signal: false,
        source_signal: empty_ssr_signal_key(),
        has_bias_m: false,
        bias_m: f64::NAN,
        has_bias_cycles: false,
        bias_cycles: f64::NAN,
        has_solution: false,
        solution: empty_ssr_solution_id(),
        has_iod_ssr: false,
        iod_ssr: 0,
        unknown_variant: [0; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
    }
}

#[allow(clippy::too_many_arguments)]
fn ssr_signal_report_to_c(
    signal: sidereon_core::ssr::GnssSignal,
    status: sidereon_core::ssr::SsrBiasStatus,
    source_signal: Option<sidereon_core::ssr::SsrRawSignal>,
    bias_m: Option<f64>,
    bias_cycles: Option<f64>,
    solution: Option<&sidereon_core::ssr::SsrSolution>,
    iod_ssr: Option<u8>,
) -> SidereonPppSsrSignalReport {
    let mut out = empty_ssr_signal_report();
    out.present = true;
    out.signal = gnss_signal_to_c(signal);
    out.status = ssr_bias_status_to_c(status, &mut out.unknown_variant);
    out.has_source_signal = source_signal.is_some();
    out.source_signal = source_signal.map_or_else(empty_ssr_signal_key, raw_signal_to_c);
    out.has_bias_m = bias_m.is_some();
    out.bias_m = bias_m.unwrap_or(f64::NAN);
    out.has_bias_cycles = bias_cycles.is_some();
    out.bias_cycles = bias_cycles.unwrap_or(f64::NAN);
    out.has_solution = solution.is_some();
    out.solution = solution.map_or_else(empty_ssr_solution_id, ssr_solution_id_to_c);
    out.has_iod_ssr = iod_ssr.is_some();
    out.iod_ssr = iod_ssr.unwrap_or(0);
    out
}

fn empty_ssr_application() -> SidereonPppSsrApplication {
    SidereonPppSsrApplication {
        present: false,
        has_transmit_time: false,
        transmit_time_j2000_s: f64::NAN,
        has_applied_orbit_clock_solution: false,
        applied_orbit_clock_solution: empty_ssr_solution_id(),
        has_observation_signals: false,
        code1_signal: [0; 3],
        code2_signal: [0; 3],
        phase1_signal: [0; 3],
        phase2_signal: [0; 3],
        code_status: 0,
        code_status_ut1: SidereonUt1Degradation::None as u32,
        has_applied_code_if_m: false,
        applied_code_if_m: f64::NAN,
        code1: empty_ssr_signal_report(),
        code2: empty_ssr_signal_report(),
        phase_status: 0,
        phase_status_ut1: SidereonUt1Degradation::None as u32,
        has_applied_phase_if_m: false,
        applied_phase_if_m: f64::NAN,
        phase1: empty_ssr_signal_report(),
        phase2: empty_ssr_signal_report(),
        unknown_variant: [0; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
    }
}

pub(crate) fn ssr_application_to_c(
    report: &sidereon_core::precise_positioning::SsrObsApplicationReport,
) -> SidereonPppSsrApplication {
    let mut out = empty_ssr_application();
    out.present = true;
    out.has_transmit_time = report.transmit_time_j2000_s.is_some();
    out.transmit_time_j2000_s = report.transmit_time_j2000_s.unwrap_or(f64::NAN);
    out.has_applied_orbit_clock_solution = report.applied_orbit_clock_solution.is_some();
    out.applied_orbit_clock_solution = report
        .applied_orbit_clock_solution
        .as_ref()
        .map_or_else(empty_ssr_solution_id, ssr_solution_id_to_c);
    if let Some(signals) = &report.observation_signals {
        out.has_observation_signals = true;
        out.code1_signal = signal_code_text(signals.code1);
        out.code2_signal = signal_code_text(signals.code2);
        out.phase1_signal = signal_code_text(signals.phase1);
        out.phase2_signal = signal_code_text(signals.phase2);
    }
    out.code_status = if_combination_status_to_c(
        &report.code_status,
        &mut out.code_status_ut1,
        &mut out.unknown_variant,
    );
    out.has_applied_code_if_m = report.applied_code_if_m.is_some();
    out.applied_code_if_m = report.applied_code_if_m.unwrap_or(f64::NAN);
    let code = |r: &Option<
        sidereon_core::precise_positioning::SsrObsSignalReport<
            sidereon_core::ssr::SsrCodeBiasQueryResult,
        >,
    >| {
        r.as_ref().map_or_else(empty_ssr_signal_report, |r| {
            let q = &r.query_result;
            ssr_signal_report_to_c(
                r.signal,
                q.status,
                q.source_signal,
                q.bias_m,
                None,
                q.solution.as_ref(),
                q.iod_ssr,
            )
        })
    };
    let phase = |r: &Option<
        sidereon_core::precise_positioning::SsrObsSignalReport<
            sidereon_core::ssr::SsrPhaseBiasQueryResult,
        >,
    >| {
        r.as_ref().map_or_else(empty_ssr_signal_report, |r| {
            let q = &r.query_result;
            ssr_signal_report_to_c(
                r.signal,
                q.status,
                q.source_signal,
                q.bias_m,
                q.bias_cycles,
                q.solution.as_ref(),
                q.iod_ssr,
            )
        })
    };
    out.code1 = code(&report.code1_report);
    out.code2 = code(&report.code2_report);
    out.phase_status = if_combination_status_to_c(
        &report.phase_status,
        &mut out.phase_status_ut1,
        &mut out.unknown_variant,
    );
    out.has_applied_phase_if_m = report.applied_phase_if_m.is_some();
    out.applied_phase_if_m = report.applied_phase_if_m.unwrap_or(f64::NAN);
    out.phase1 = phase(&report.phase1_report);
    out.phase2 = phase(&report.phase2_report);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unplaced_observation_v2_keeps_ssr_size_in_owned_variable_buffer() {
        let source = [sidereon_core::precise_positioning::UnplacedObservation {
            epoch_index: 4,
            satellite_id: "G07".to_owned(),
            ambiguity_id: "G07:L1C".to_owned(),
            reason: sidereon_core::precise_positioning::UnplacedObservationReason::SsrCorrectionExceedsLimit(
                sidereon_core::ssr::SsrCorrectionSize {
                    orbit_m: 126.75,
                    clock_m: -60.125,
                },
            ),
        }];
        let converted = ppp_unplaced_observations_v2_to_c("test", &source).unwrap();
        drop(source);
        assert_eq!(converted.len(), 1);
        assert_eq!(converted[0].epoch_index, 4);
        assert_eq!(
            converted[0].reason,
            SidereonPppUnplacedObservationReason::SsrCorrectionExceedsLimit
        );
        assert!(converted[0].has_size);
        assert_eq!(converted[0].orbit_m, 126.75);
        assert_eq!(converted[0].clock_m, -60.125);

        let mut output = [SidereonPppUnplacedObservationV2 {
            epoch_index: 0,
            satellite_id: ppp_id_token(""),
            ambiguity_id: ppp_id_token(""),
            reason: SidereonPppUnplacedObservationReason::Unknown,
            unknown_variant: [0; SIDEREON_UNKNOWN_VARIANT_C_BYTES],
            has_size: false,
            orbit_m: 0.0,
            clock_m: 0.0,
        }];
        let mut written = 0;
        let mut required = 0;
        unsafe {
            copy_prefix_to_c(
                "test",
                "out",
                &converted,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        }
        .unwrap();
        assert_eq!((written, required), (0, 1));
        unsafe {
            copy_prefix_to_c(
                "test",
                "out",
                &converted,
                output.as_mut_ptr(),
                output.len(),
                &mut written,
                &mut required,
            )
        }
        .unwrap();
        assert_eq!((written, required), (1, 1));
        assert_eq!(output[0].satellite_id.bytes[0], b'G' as c_char);
        assert_eq!(output[0].satellite_id.bytes[1], b'0' as c_char);
        assert_eq!(output[0].satellite_id.bytes[2], b'7' as c_char);
        assert_eq!(output[0].satellite_id.bytes[3], 0);
        assert_eq!(output[0].clock_m.to_bits(), (-60.125f64).to_bits());
    }

    fn core_position_covariance(offset: f64) -> sidereon_core::geometry::PositionCovariance {
        sidereon_core::geometry::PositionCovariance {
            ecef_m2: [
                [1.0 + offset, 0.1 + offset, 0.2 + offset],
                [0.3 + offset, 2.0 + offset, 0.4 + offset],
                [0.5 + offset, 0.6 + offset, 3.0 + offset],
            ],
            enu_m2: [
                [4.0 + offset, 0.7 + offset, 0.8 + offset],
                [0.9 + offset, 5.0 + offset, 1.0 + offset],
                [1.1 + offset, 1.2 + offset, 6.0 + offset],
            ],
        }
    }

    fn core_temporal() -> sidereon_core::precise_positioning::TemporalCorrelationSummary {
        sidereon_core::precise_positioning::TemporalCorrelationSummary {
            lag1_autocorrelation: 0.42,
            decorrelation_time_epochs: 1.5,
            decorrelation_time_s: Some(45.0),
            nominal_sample_count: 18,
            effective_sample_count: 9.5,
            variance_inflation_factor: 1.9,
            arcs_used: 6,
        }
    }

    fn core_float_solution() -> PppFloatSolutionInner {
        PppFloatSolutionInner {
            position_m: [1.0, 2.0, 3.0],
            position_covariance: core_position_covariance(0.0),
            formal_position_covariance: core_position_covariance(10.0),
            posterior_variance_factor: 2.5,
            posterior_variance_factor_estimated: true,
            position_covariance_scale_factor: 2.5,
            temporal_position_covariance: core_position_covariance(20.0),
            temporal_position_covariance_scale_factor: 4.75,
            temporal_correlation: core_temporal(),
            epoch_clocks_m: vec![0.0],
            ambiguities_m: BTreeMap::new(),
            residual_ionosphere_m: BTreeMap::new(),
            ztd_residual_m: None,
            tropo_gradient_north_m: Some(0.012),
            tropo_gradient_east_m: Some(-0.034),
            tropo_gradient_covariance_m2: Some([[0.1, 0.02], [0.02, 0.2]]),
            formal_tropo_gradient_covariance_m2: Some([[0.3, 0.04], [0.04, 0.4]]),
            residuals_m: Vec::new(),
            used_sats: Vec::new(),
            iterations: 3,
            converged: true,
            status: PppFloatStatus::StateTolerance,
            code_rms_m: 0.0,
            phase_rms_m: 0.0,
            weighted_rms_m: 0.0,
            ssr_bias_exclusions: vec![sidereon_core::precise_positioning::SsrBiasExclusion {
                epoch_index: 0,
                satellite_id: "G03".to_owned(),
                ambiguity_id: "G03".to_owned(),
                code_bias_missing: true,
                phase_bias_missing: false,
                transmit_time_failure: None,
                application: None,
            }],
            unplaced_observations: vec![sidereon_core::precise_positioning::UnplacedObservation {
                epoch_index: 0,
                satellite_id: "G04".to_owned(),
                ambiguity_id: "G04".to_owned(),
                reason:
                    sidereon_core::precise_positioning::UnplacedObservationReason::CodeNotPositive,
            }],
            solved_epoch_indices: vec![0],
            residual_screen: true,
            solve_options: sidereon_core::precise_positioning::FloatSolveOptions::default(),
            residual_screen_removals: vec![(0, "G02".to_owned())],
        }
    }

    #[test]
    fn ppp_float_solution_carries_every_solve_record() {
        let inner = core_float_solution();
        let solution = SidereonPppFloatSolution {
            inner: inner.clone(),
        };

        let mut posterior_variance_factor = 0.0;
        assert_eq!(
            unsafe {
                sidereon_ppp_float_solution_posterior_variance_factor(
                    &solution,
                    &mut posterior_variance_factor,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(posterior_variance_factor, 2.5);

        let mut decorrelation_time_epochs = 0.0;
        assert_eq!(
            unsafe {
                sidereon_ppp_float_solution_decorrelation_time_epochs(
                    &solution,
                    &mut decorrelation_time_epochs,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(decorrelation_time_epochs, 1.5);

        let equal_solution = SidereonPppFloatSolution {
            inner: inner.clone(),
        };
        let mut unequal_inner = inner.clone();
        unequal_inner.posterior_variance_factor = 9.0;
        let unequal_solution = SidereonPppFloatSolution {
            inner: unequal_inner,
        };
        let mut equal = false;
        assert_eq!(
            unsafe { sidereon_ppp_float_solution_equal(&solution, &equal_solution, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(equal);
        assert_eq!(
            unsafe { sidereon_ppp_float_solution_equal(&solution, &unequal_solution, &mut equal) },
            SidereonStatus::Ok
        );
        assert!(!equal);
        let metadata = ppp_float_metadata(&solution.inner);
        assert_eq!(
            metadata.solved_epoch_count,
            inner.solved_epoch_indices.len()
        );
        assert_eq!(
            metadata.ssr_bias_exclusion_count,
            inner.ssr_bias_exclusions.len()
        );
        assert_eq!(
            metadata.unplaced_observation_count,
            inner.unplaced_observations.len()
        );
        assert_eq!(metadata.residual_screen, inner.residual_screen);
        assert_eq!(
            metadata.residual_screen_removal_count,
            inner.residual_screen_removals.len()
        );
        assert_eq!(
            metadata.solve_options.max_iterations,
            inner.solve_options.max_iterations
        );

        let mut written = 0;
        let mut required = 0;
        let mut epochs = [usize::MAX; 2];
        let status = unsafe {
            sidereon_ppp_float_solution_solved_epochs(
                &solution,
                epochs.as_mut_ptr(),
                epochs.len(),
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(
            (written, required, epochs[0]),
            (
                inner.solved_epoch_indices.len(),
                inner.solved_epoch_indices.len(),
                inner.solved_epoch_indices[0]
            )
        );

        let mut exclusion = std::mem::MaybeUninit::<SidereonPppSsrBiasExclusion>::uninit();
        let status = unsafe {
            sidereon_ppp_float_solution_ssr_bias_exclusions(
                &solution,
                exclusion.as_mut_ptr(),
                1,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let exclusion = unsafe { exclusion.assume_init() };
        let core_exclusion = &inner.ssr_bias_exclusions[0];
        assert_eq!(
            (exclusion.code_bias_missing, exclusion.phase_bias_missing),
            (
                core_exclusion.code_bias_missing,
                core_exclusion.phase_bias_missing
            )
        );

        let mut unplaced = std::mem::MaybeUninit::<SidereonPppUnplacedObservation>::uninit();
        let status = unsafe {
            sidereon_ppp_float_solution_unplaced_observations(
                &solution,
                unplaced.as_mut_ptr(),
                1,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(
            (written, required),
            (
                inner.unplaced_observations.len(),
                inner.unplaced_observations.len()
            )
        );
        let unplaced = unsafe { unplaced.assume_init() };
        assert_eq!(
            unplaced.epoch_index,
            inner.unplaced_observations[0].epoch_index
        );
        assert_eq!(
            unplaced.reason,
            SidereonPppUnplacedObservationReason::CodeNotPositive
        );

        let mut removal = std::mem::MaybeUninit::<SidereonPppEpochObservation>::uninit();
        let status = unsafe {
            sidereon_ppp_float_solution_residual_screen_removals(
                &solution,
                removal.as_mut_ptr(),
                1,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, SidereonStatus::Ok);
        let removal = unsafe { removal.assume_init() };
        assert_eq!(removal.epoch_index, inner.residual_screen_removals[0].0);
        assert_eq!(
            removal.ambiguity_id.bytes[..3],
            [b'G' as c_char, b'0' as c_char, b'2' as c_char]
        );
    }

    #[test]
    fn ppp_covariance_temporal_and_gradient_accessors_match_core_fields() {
        let inner = core_float_solution();
        let solution = SidereonPppFloatSolution {
            inner: inner.clone(),
        };

        let mut covariances = empty_ppp_position_covariances();
        let status = unsafe {
            sidereon_ppp_float_solution_position_covariances(&solution, &mut covariances)
        };
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(
            covariances.posterior.ecef_m2,
            flatten_mat3(inner.position_covariance.ecef_m2)
        );
        assert_eq!(
            covariances.formal.enu_m2,
            flatten_mat3(inner.formal_position_covariance.enu_m2)
        );
        assert_eq!(
            covariances.temporal.ecef_m2,
            flatten_mat3(inner.temporal_position_covariance.ecef_m2)
        );
        assert_eq!(
            covariances.posterior_scale_factor,
            inner.position_covariance_scale_factor
        );
        assert_eq!(
            covariances.temporal_scale_factor,
            inner.temporal_position_covariance_scale_factor
        );

        let mut temporal = empty_ppp_temporal_correlation();
        let status =
            unsafe { sidereon_ppp_float_solution_temporal_correlation(&solution, &mut temporal) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(temporal.has_lag1_autocorrelation);
        assert_eq!(
            temporal.lag1_autocorrelation,
            inner.temporal_correlation.lag1_autocorrelation
        );
        assert!(temporal.has_decorrelation_time_s);
        let core_temporal = &inner.temporal_correlation;
        assert_eq!(
            temporal.decorrelation_time_s.to_bits(),
            core_temporal
                .decorrelation_time_s
                .expect("decorrelation time")
                .to_bits()
        );
        assert_eq!(
            temporal.nominal_sample_count,
            core_temporal.nominal_sample_count
        );
        assert_eq!(
            temporal.effective_sample_count.to_bits(),
            core_temporal.effective_sample_count.to_bits()
        );
        assert_eq!(
            temporal.variance_inflation_factor.to_bits(),
            core_temporal.variance_inflation_factor.to_bits()
        );
        assert_eq!(temporal.arcs_used, core_temporal.arcs_used);

        let mut gradient = empty_ppp_tropo_gradient();
        let status =
            unsafe { sidereon_ppp_float_solution_tropo_gradient(&solution, &mut gradient) };
        assert_eq!(status, SidereonStatus::Ok);
        assert!(gradient.has_gradient);
        assert_eq!(
            gradient.north_m.to_bits(),
            inner.tropo_gradient_north_m.expect("north").to_bits()
        );
        assert_eq!(
            gradient.east_m.to_bits(),
            inner.tropo_gradient_east_m.expect("east").to_bits()
        );
        let flat = |m: [[f64; 2]; 2]| [m[0][0], m[0][1], m[1][0], m[1][1]].map(f64::to_bits);
        assert!(gradient.has_covariance_m2);
        assert_eq!(
            gradient.covariance_m2.map(f64::to_bits),
            flat(inner.tropo_gradient_covariance_m2.expect("covariance"))
        );
        assert!(gradient.has_formal_covariance_m2);
        assert_eq!(
            gradient.formal_covariance_m2.map(f64::to_bits),
            flat(
                inner
                    .formal_tropo_gradient_covariance_m2
                    .expect("formal covariance")
            )
        );
    }
}
