//! The NeQuick-G arithmetic of the direct calls and of every solve that takes it.

use super::*;
use crate::fde::*;
use crate::spp::*;
use crate::static_positioning::*;
use sidereon_core::atmosphere::{nequick_g_delay_m, nequick_g_stec_tecu};
use sidereon_core::positioning::{
    solve_with_doppler_velocity_with_options, solve_with_exact_epoch_and_policy,
    solve_with_placement_pseudoranges, DopplerVelocityOptions, ExactSolveInputs,
    GalileoIonosphereModel, SppPlacementOptions,
};
use sidereon_core::quality::{fde_spp, FdeSppOptions};

const EXACT: u32 = SidereonNequickGArithmetic::Exact as u32;
const FAST: u32 = SidereonNequickGArithmetic::Fast as u32;

const NAV: &str = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
const OBS: &str = include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
const SP3: &[u8] = include_bytes!("../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3");

// The two arithmetics differ by about 1e-12 m, which the metre-sized terms of a
// solve mostly round away. With these coefficients and the RTKLIB troposphere
// they do not.
const AI0: f64 = 62.875092;
const NAV_AI0: &str = "2.0002e+01";

type Bits = Vec<u64>;

fn solution_bits(solution: &ReceiverSolution) -> Bits {
    let position = &solution.position;
    [
        position.x_m,
        position.y_m,
        position.z_m,
        solution.rx_clock_s,
    ]
    .iter()
    .chain(&solution.residuals_m)
    .map(|value| value.to_bits())
    .collect()
}

fn static_bits(solution: &CoreStaticSolution) -> Bits {
    let position = &solution.position;
    [position.x_m, position.y_m, position.z_m]
        .into_iter()
        .chain(solution.residuals_m.iter().map(|row| row.residual_m))
        .map(f64::to_bits)
        .collect()
}

fn rinex_bits(solutions: &[RinexSppEpochSolution]) -> Bits {
    solutions
        .iter()
        .flat_map(|epoch| solution_bits(epoch.solution.as_ref().expect("solved epoch")))
        .collect()
}

/// The result of a call and its bits. A refused call has no handle.
unsafe fn take<T>(
    call: impl FnOnce(*mut *mut T) -> SidereonStatus,
    bits: impl FnOnce(&T) -> Bits,
) -> Result<Bits, SidereonStatus> {
    let mut handle = ptr::dangling_mut::<T>();
    let status = call(&mut handle);
    if status != SidereonStatus::Ok {
        assert!(handle.is_null());
        return Err(status);
    }
    Ok(bits(&Box::from_raw(handle)))
}

type Call<'a> = Box<dyn Fn(Option<u32>) -> Result<Bits, SidereonStatus> + 'a>;
type Engine<'a> = Box<dyn Fn(Option<NequickGArithmetic>) -> Bits + 'a>;

/// One solve: the C call, without a code or with one, and the engine's.
struct Case<'a> {
    name: &'static str,
    call: Call<'a>,
    engine: Engine<'a>,
}

fn check(case: &Case<'_>) {
    let name = case.name;
    let engine_default = (case.engine)(None);
    let engine_exact = (case.engine)(Some(NequickGArithmetic::Exact));
    let engine_fast = (case.engine)(Some(NequickGArithmetic::Fast));
    assert_eq!(engine_default, engine_exact, "{name}");
    assert_ne!(engine_exact, engine_fast, "{name}");
    assert_eq!((case.call)(None), Ok(engine_default), "{name}");
    assert_eq!((case.call)(Some(EXACT)), Ok(engine_exact), "{name}");
    assert_eq!((case.call)(Some(FAST)), Ok(engine_fast), "{name}");
    assert_eq!(
        (case.call)(Some(2)),
        Err(SidereonStatus::InvalidArgument),
        "{name}"
    );
    let mut message = [0u8; 256];
    let length = unsafe { sidereon_last_error_message(message.as_mut_ptr().cast(), message.len()) };
    assert_eq!(
        std::str::from_utf8(&message[..length]).expect("UTF-8 message"),
        format!("{name}_with_nequick_g_arithmetic: invalid nequick_g_arithmetic 2")
    );
}

/// Calls the function, or the one with a code and that code before the outputs.
macro_rules! call {
    ($code:expr, $base:ident, $coded:ident, ($($arg:expr),*), ($($out:expr),*)) => {
        match $code {
            None => $base($($arg,)* $($out),*),
            Some(code) => $coded($($arg,)* code, $($out),*),
        }
    };
}

/// Runs the engine call with the source itself or with the chosen arithmetic.
macro_rules! engine {
    ($arithmetic:expr, $source:expr, |$eph:ident| $body:expr) => {
        match $arithmetic {
            None => {
                let $eph = $source;
                $body
            }
            Some(arithmetic) => {
                let $eph = &NequickGArithmeticSource::new($source, arithmetic);
                $body
            }
        }
    };
}

/// Six GPS and two Galileo satellites of the first epoch, with `ai0`.
struct Epoch {
    tokens: Vec<CString>,
    rows: Vec<SidereonObservation>,
    inputs: SolveInputs,
}

impl Epoch {
    fn new(ai0: f64) -> Self {
        let nav = sidereon::parse_rinex_nav(NAV).expect("navigation fixture");
        let obs = sidereon::parse_rinex_obs(OBS).expect("observation fixture");
        let options = RinexSppOptions::default_for(&obs)
            .expect("default signals")
            .with_galileo_ionosphere(GalileoIonosphereModel::NequickG);
        let assembled =
            sidereon::spp_inputs_from_rinex_obs(&obs, &nav, &options).expect("assembled inputs");
        let mut inputs = assembled[0].inputs.clone();
        let coefficients = inputs.galileo_nequick.as_mut().expect("GAL coefficients");
        coefficients.ai0 = ai0;
        let mut kept = [(GnssSystem::Gps, 6), (GnssSystem::Galileo, 2)];
        inputs.observations.retain(|observation| {
            kept.iter_mut().any(|(system, count)| {
                let keep = observation.satellite_id.system == *system && *count > 0;
                *count -= usize::from(keep);
                keep
            })
        });
        assert_eq!(inputs.observations.len(), 8);
        let tokens: Vec<CString> = inputs
            .observations
            .iter()
            .map(|row| CString::new(row.satellite_id.to_string()).expect("token"))
            .collect();
        let rows = inputs
            .observations
            .iter()
            .zip(&tokens)
            .map(|(row, token)| SidereonObservation {
                sat_id: token.as_ptr(),
                pseudorange_m: row.pseudorange_m,
            })
            .collect();
        Self {
            tokens,
            rows,
            inputs,
        }
    }

    fn c_inputs(&self) -> SidereonSppInputsV3 {
        let mut out = std::mem::MaybeUninit::uninit();
        let status = unsafe { sidereon_spp_inputs_v3_init(out.as_mut_ptr()) };
        assert_eq!(status, SidereonStatus::Ok);
        let mut out = unsafe { out.assume_init() };
        let from = &self.inputs;
        out.base.base.observations = self.rows.as_ptr();
        out.base.base.observation_count = self.rows.len();
        out.base.base.t_rx_j2000_s = from.t_rx_j2000_s;
        out.base.base.t_rx_second_of_day_s = from.t_rx_second_of_day_s;
        out.base.base.day_of_year = from.day_of_year;
        out.base.base.initial_guess = from.initial_guess;
        out.base.base.ionosphere = true;
        out.base.base.troposphere = true;
        out.models.troposphere_model = SidereonTroposphereModel::Rtklib as u32;
        out.base.base.klobuchar_alpha = from.klobuchar.alpha;
        out.base.base.klobuchar_beta = from.klobuchar.beta;
        let nequick = from.galileo_nequick.expect("GAL coefficients");
        out.galileo_nequick = SidereonGalileoNequickCoeffs {
            present: true,
            ai0: nequick.ai0,
            ai1: nequick.ai1,
            ai2: nequick.ai2,
        };
        out
    }
}

fn receiver(solution: &SidereonSppSolution) -> Bits {
    solution_bits(&solution.inner)
}

fn batch(solution: &SidereonSppBatch) -> Bits {
    solution
        .inner
        .iter()
        .flat_map(|row| match row {
            Ok(row) => solution_bits(row),
            Err(_) => panic!("solved row"),
        })
        .collect()
}

/// The solves that take any source, here with `source`.
fn source_cases<'a, S: EphemerisSource>(
    source: &'a S,
    reference: &'a SidereonEphemerisSourceRef,
    c: &'a SidereonSppInputsV3,
    inputs: &'a SolveInputs,
    fde: &'a SidereonFdeOptions,
    robust: &'a SidereonSppRobustConfig,
) -> Vec<Case<'a>> {
    let epoch =
        sidereon_core::astro::time::ExactEpoch::from_j2000_seconds(inputs.t_rx_j2000_s).unwrap();
    let c_epoch = SidereonExactEpoch { inner: epoch };
    let rows: Vec<SidereonSppPlacementPseudorange> =
        unsafe { slice::from_raw_parts(c.base.base.observations, c.base.base.observation_count) }
            .iter()
            .map(|row| SidereonSppPlacementPseudorange {
                satellite: row.sat_id,
                pseudorange_m: row.pseudorange_m,
            })
            .collect();
    let placed: BTreeMap<_, _> = inputs
        .observations
        .iter()
        .map(|row| (row.satellite_id, row.pseudorange_m))
        .collect();
    vec![
        Case {
            name: "sidereon_solve_spp_v3",
            call: Box::new(move |code| unsafe {
                take(
                    |out| {
                        call!(
                            code,
                            sidereon_solve_spp_v3,
                            sidereon_solve_spp_v3_with_nequick_g_arithmetic,
                            (reference, c),
                            (out)
                        )
                    },
                    receiver,
                )
            }),
            engine: Box::new(move |arithmetic| {
                solution_bits(
                    &engine!(arithmetic, source, |eph| sidereon::solve_spp(
                        eph,
                        inputs,
                        false,
                        SolvePolicy::default()
                    ))
                    .expect("engine solve"),
                )
            }),
        },
        Case {
            name: "sidereon_solve_spp_v3_at_exact_epoch",
            call: Box::new(move |code| unsafe {
                take(
                    |out| {
                        call!(
                            code,
                            sidereon_solve_spp_v3_at_exact_epoch,
                            sidereon_solve_spp_v3_at_exact_epoch_with_nequick_g_arithmetic,
                            (reference, c, &c_epoch),
                            (out)
                        )
                    },
                    receiver,
                )
            }),
            engine: Box::new(move |arithmetic| {
                let exact = ExactSolveInputs {
                    inputs: inputs.clone(),
                    receive_epoch: epoch,
                };
                solution_bits(
                    &engine!(arithmetic, source, |eph| solve_with_exact_epoch_and_policy(
                        eph,
                        &exact,
                        false,
                        SolvePolicy::default()
                    ))
                    .expect("engine solve"),
                )
            }),
        },
        Case {
            name: "sidereon_solve_spp_with_placement_pseudoranges",
            call: Box::new(move |code| unsafe {
                let placement = SidereonSppPlacementOptionsV1 {
                    pseudoranges: rows.as_ptr(),
                    count: rows.len(),
                    beidou_if_bias_corrected: 0,
                };
                take(
                    |out| {
                        call!(
                            code,
                            sidereon_solve_spp_with_placement_pseudoranges,
                            sidereon_solve_spp_with_placement_pseudoranges_with_nequick_g_arithmetic,
                            (reference, c, &placement),
                            (out)
                        )
                    },
                    receiver,
                )
            }),
            engine: Box::new(move |arithmetic| {
                solution_bits(
                    &engine!(arithmetic, source, |eph| solve_with_placement_pseudoranges(
                        eph,
                        inputs,
                        SppPlacementOptions::new(&placed),
                        false
                    ))
                    .expect("engine solve"),
                )
            }),
        },
        Case {
            name: "sidereon_fde_solve_with_source",
            call: Box::new(move |code| unsafe {
                take(
                    |out| {
                        call!(
                            code,
                            sidereon_fde_solve_with_source,
                            sidereon_fde_solve_with_source_with_nequick_g_arithmetic,
                            (reference, c, fde),
                            (out)
                        )
                    },
                    |solution: &SidereonFdeSolution| solution_bits(&solution.solution),
                )
            }),
            engine: Box::new(move |arithmetic| engine_fde(source, inputs, arithmetic)),
        },
        Case {
            name: "sidereon_robust_fde_solve_with_source",
            call: Box::new(move |code| unsafe {
                take(
                    |out| {
                        call!(
                            code,
                            sidereon_robust_fde_solve_with_source,
                            sidereon_robust_fde_solve_with_source_with_nequick_g_arithmetic,
                            (reference, c, robust, fde),
                            (out)
                        )
                    },
                    |solution: &SidereonFdeSolution| solution_bits(&solution.solution),
                )
            }),
            engine: Box::new(move |arithmetic| engine_robust_fde(source, inputs, arithmetic)),
        },
    ]
}

fn engine_fde<S: EphemerisSource>(
    source: &S,
    inputs: &SolveInputs,
    arithmetic: Option<NequickGArithmetic>,
) -> Bits {
    let options = FdeSppOptions::default();
    solution_bits(
        &engine!(arithmetic, source, |eph| fde_spp(
            eph, inputs, false, &options
        ))
        .expect("engine FDE")
        .solution,
    )
}

fn engine_robust_fde<S: EphemerisSource>(
    source: &S,
    inputs: &SolveInputs,
    arithmetic: Option<NequickGArithmetic>,
) -> Bits {
    let options = FdeSppOptions::default();
    let robust = RobustConfig::default();
    solution_bits(
        &engine!(arithmetic, source, |eph| spp_robust_fde_driver(
            eph, inputs, false, robust, &options
        ))
        .expect("engine FDE")
        .solution,
    )
}

fn engine_doppler<S: EphemerisSource + ObservableEphemerisSource>(
    source: &S,
    inputs: &SolveInputs,
    arithmetic: Option<NequickGArithmetic>,
) -> Bits {
    let options = DopplerVelocityOptions::default();
    solution_bits(
        &engine!(arithmetic, source, |eph| {
            solve_with_doppler_velocity_with_options(eph, inputs, &[], false, options)
        })
        .expect("engine solve")
        .receiver,
    )
}

fn engine_static<S: EphemerisSource>(
    source: &S,
    inputs: &SolveInputs,
    arithmetic: Option<NequickGArithmetic>,
) -> Bits {
    let epochs = [CoreStaticEpoch::from_solve_inputs(inputs.clone())];
    // The C options state no start.
    let options = CoreStaticSolveOptions::default()
        .with_troposphere_model(inputs.troposphere_model)
        .with_start_of_first_epoch(std::slice::from_ref(inputs));
    static_bits(
        &engine!(arithmetic, source, |eph| core_solve_static(
            eph, &epochs, options
        ))
        .expect("engine static solve"),
    )
}

fn static_epoch(inputs: SidereonSppInputsV3) -> SidereonStaticPositionEpochV3 {
    let mut out = std::mem::MaybeUninit::uninit();
    let status = unsafe { sidereon_static_position_epoch_v3_init(out.as_mut_ptr()) };
    assert_eq!(status, SidereonStatus::Ok);
    let mut out: SidereonStaticPositionEpochV3 = unsafe { out.assume_init() };
    out.inputs = inputs;
    out
}

fn fde_options() -> SidereonFdeOptions {
    let mut out = std::mem::MaybeUninit::uninit();
    let status = unsafe { sidereon_fde_options_init(out.as_mut_ptr()) };
    assert_eq!(status, SidereonStatus::Ok);
    unsafe { out.assume_init() }
}

fn robust_config() -> SidereonSppRobustConfig {
    let engine = RobustConfig::default();
    SidereonSppRobustConfig {
        huber_k: engine.huber_k,
        scale_floor_m: engine.scale_floor_m,
        max_outer: engine.max_outer,
        outer_tol_m: engine.outer_tol_m,
    }
}

fn broadcast(nav: &str) -> Box<SidereonBroadcastEphemeris> {
    let mut out = ptr::null_mut();
    let status =
        unsafe { sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut out) };
    assert_eq!(status, SidereonStatus::Ok);
    unsafe { Box::from_raw(out) }
}

fn source_ref<T>(
    handle: *const T,
    make: unsafe extern "C" fn(*const T, *mut SidereonEphemerisSourceRef) -> SidereonStatus,
) -> SidereonEphemerisSourceRef {
    let mut out = std::mem::MaybeUninit::uninit();
    let status = unsafe { make(handle, out.as_mut_ptr()) };
    assert_eq!(status, SidereonStatus::Ok);
    unsafe { out.assume_init() }
}

#[test]
fn direct_calls_take_the_arithmetic() {
    let coefficients = GalileoNequickCoeffs {
        ai0: 80.0,
        ai1: 0.1,
        ai2: 0.05,
    };
    let ray = NequickGRayEval {
        month: 6,
        utc_hours: 12.5,
        station_lon_deg: 9.0,
        station_lat_deg: 45.0,
        station_height_m: 100.0,
        satellite_lon_deg: 40.0,
        satellite_lat_deg: 20.0,
        satellite_height_m: 2.3222e7,
    };
    let c_ray = SidereonNequickGRay {
        month: ray.month,
        utc_hours: ray.utc_hours,
        station_lon_deg: ray.station_lon_deg,
        station_lat_deg: ray.station_lat_deg,
        station_height_m: ray.station_height_m,
        satellite_lon_deg: ray.satellite_lon_deg,
        satellite_lat_deg: ray.satellite_lat_deg,
        satellite_height_m: ray.satellite_height_m,
    };
    let frequency_hz = 1_575_420_000.0;
    let GalileoNequickCoeffs { ai0, ai1, ai2 } = coefficients;
    let stec = |code: Option<u32>| {
        let mut out = f64::NAN;
        let status = unsafe {
            call!(
                code,
                sidereon_nequick_g_stec_tecu,
                sidereon_nequick_g_stec_tecu_with_arithmetic,
                (ai0, ai1, ai2, &c_ray),
                (&mut out)
            )
        };
        (status, out.to_bits())
    };
    let delay = |code: Option<u32>| {
        let mut out = f64::NAN;
        let status = unsafe {
            call!(
                code,
                sidereon_nequick_g_delay_m,
                sidereon_nequick_g_delay_m_with_arithmetic,
                (ai0, ai1, ai2, &c_ray, frequency_hz),
                (&mut out)
            )
        };
        (status, out.to_bits())
    };
    let ok = |value: f64| (SidereonStatus::Ok, value.to_bits());
    let engine_stec = |arithmetic| {
        nequick_g_stec_tecu_with_arithmetic(&coefficients, &ray, arithmetic).expect("slant TEC")
    };
    let engine_delay = |arithmetic| {
        nequick_g_delay_m_with_arithmetic(&coefficients, &ray, frequency_hz, arithmetic)
            .expect("delay")
    };
    let exact = NequickGArithmetic::Exact;
    let fast = NequickGArithmetic::Fast;
    assert_ne!(engine_stec(exact), engine_stec(fast));
    assert_ne!(engine_delay(exact), engine_delay(fast));
    assert_eq!(
        stec(None),
        ok(nequick_g_stec_tecu(&coefficients, &ray).unwrap())
    );
    assert_eq!(stec(None), ok(engine_stec(exact)));
    assert_eq!(stec(Some(EXACT)), ok(engine_stec(exact)));
    assert_eq!(stec(Some(FAST)), ok(engine_stec(fast)));
    assert_eq!(
        delay(None),
        ok(nequick_g_delay_m(&coefficients, &ray, frequency_hz).unwrap())
    );
    assert_eq!(delay(None), ok(engine_delay(exact)));
    assert_eq!(delay(Some(EXACT)), ok(engine_delay(exact)));
    assert_eq!(delay(Some(FAST)), ok(engine_delay(fast)));
    for code in [2, u32::MAX] {
        let refused = (SidereonStatus::InvalidArgument, 0.0f64.to_bits());
        assert_eq!(stec(Some(code)), refused);
        assert_eq!(delay(Some(code)), refused);
    }
}

/// Every case with the broadcast source, for `epoch`.
fn with_broadcast_cases(epoch: &Epoch, run: impl FnOnce(Vec<Case<'_>>)) {
    let mut handle = broadcast(NAV);
    // The coefficients are chosen for the records this policy selects.
    let options = crate::broadcast::SidereonBroadcastOptionsV1 {
        selection_policy: SidereonBroadcastSelectionPolicy::RtklibNearestReference as u32,
        ..crate::broadcast::sidereon_broadcast_options_v1_default()
    };
    let status = unsafe { sidereon_broadcast_ephemeris_set_options_v1(handle.as_mut(), &options) };
    assert_eq!(status, SidereonStatus::Ok);
    let source = handle.inner.as_ref();
    let c = epoch.c_inputs();
    let inputs = unsafe { build_spp_solve_inputs_v3("test", &c) }.expect("valid inputs");
    let (fde, robust) = (fde_options(), robust_config());
    let epochs = [static_epoch(c)];
    let reference = source_ref(handle.as_ref(), sidereon_ephemeris_source_ref_broadcast);
    let (broadcast, c, inputs) = (handle.as_ref(), &c, &inputs);
    let (fde, robust, epochs) = (&fde, &robust, &epochs);
    let mut cases = source_cases(source, &reference, c, inputs, fde, robust);
    cases.push(Case {
        name: "sidereon_fde_solve_broadcast_v2",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_fde_solve_broadcast_v2,
                        sidereon_fde_solve_broadcast_v2_with_nequick_g_arithmetic,
                        (broadcast, c, fde),
                        (out)
                    )
                },
                |solution: &SidereonFdeSolution| solution_bits(&solution.solution),
            )
        }),
        engine: Box::new(move |arithmetic| engine_fde(source, inputs, arithmetic)),
    });
    cases.push(Case {
        name: "sidereon_robust_fde_solve_broadcast_v2",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_robust_fde_solve_broadcast_v2,
                        sidereon_robust_fde_solve_broadcast_v2_with_nequick_g_arithmetic,
                        (broadcast, c, robust, fde),
                        (out)
                    )
                },
                |solution: &SidereonFdeSolution| solution_bits(&solution.solution),
            )
        }),
        engine: Box::new(move |arithmetic| engine_robust_fde(source, inputs, arithmetic)),
    });
    cases.push(Case {
        name: "sidereon_solve_broadcast_with_doppler_velocity_v3",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_solve_broadcast_with_doppler_velocity_v3,
                        sidereon_solve_broadcast_with_doppler_velocity_v3_with_nequick_g_arithmetic,
                        (broadcast, c, ptr::null(), 0, ptr::null()),
                        (out)
                    )
                },
                |solution: &SidereonSppDopplerSolution| solution_bits(&solution.receiver),
            )
        }),
        engine: Box::new(move |arithmetic| engine_doppler(source, inputs, arithmetic)),
    });
    cases.push(Case {
        name: "sidereon_solve_static_position_broadcast_v3",
        call: Box::new(move |code| unsafe {
            let mut error = SidereonStaticPositionErrorKind::None;
            take(
                |out| {
                    call!(
                        code,
                        sidereon_solve_static_position_broadcast_v3,
                        sidereon_solve_static_position_broadcast_v3_with_nequick_g_arithmetic,
                        (broadcast, epochs.as_ptr(), 1, ptr::null()),
                        (&mut error, out)
                    )
                },
                |solution: &SidereonStaticPositionSolution| static_bits(&solution.inner),
            )
        }),
        engine: Box::new(move |arithmetic| engine_static(source, inputs, arithmetic)),
    });
    run(cases);
}

/// Every case with the SP3 source, for `epoch`.
fn with_sp3_cases(epoch: &Epoch, run: impl FnOnce(Vec<Case<'_>>)) {
    let handle = SidereonSp3::new(Sp3::parse(SP3).expect("SP3 fixture"));
    let source = &handle.inner;
    let c = epoch.c_inputs();
    let inputs = unsafe { build_spp_solve_inputs_v3("test", &c) }.expect("valid inputs");
    let (fde, robust) = (fde_options(), robust_config());
    let policy = c.base.policy;
    let epochs = [static_epoch(c)];
    let batch_rows = [SidereonSppBatchInputV3 {
        struct_size: size_of::<SidereonSppBatchInputV3>() as u32,
        abi_version: SIDEREON_SPP_BATCH_INPUT_V3_ABI_VERSION,
        inputs: c,
    }];
    let reference = source_ref(&handle, sidereon_ephemeris_source_ref_sp3);
    let (sp3, c, inputs, policy) = (&handle, &c, &inputs, &policy);
    let (fde, robust, epochs, batch_rows) = (&fde, &robust, &epochs, &batch_rows);
    let mut cases = source_cases(source, &reference, c, inputs, fde, robust);
    let engine_batch = move |arithmetic: Option<NequickGArithmetic>| {
        let rows = slice::from_ref(inputs);
        engine!(arithmetic, source, |eph| sidereon::solve_spp_batch_serial(
            eph,
            rows,
            false,
            SolvePolicy::default()
        ))
        .iter()
        .flat_map(|row| solution_bits(row.as_ref().expect("engine row")))
        .collect::<Bits>()
    };
    cases.push(Case {
        name: "sidereon_solve_spp_batch_serial_v3",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_solve_spp_batch_serial_v3,
                        sidereon_solve_spp_batch_serial_v3_with_nequick_g_arithmetic,
                        (sp3, c, 1, false, policy),
                        (out)
                    )
                },
                batch,
            )
        }),
        engine: Box::new(engine_batch),
    });
    cases.push(Case {
        name: "sidereon_solve_spp_batch_parallel_v3",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_solve_spp_batch_parallel_v3,
                        sidereon_solve_spp_batch_parallel_v3_with_nequick_g_arithmetic,
                        (sp3, c, 1, false, policy),
                        (out)
                    )
                },
                batch,
            )
        }),
        engine: Box::new(engine_batch),
    });
    cases.push(Case {
        name: "sidereon_solve_spp_batch_v3_serial",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_solve_spp_batch_v3_serial,
                        sidereon_solve_spp_batch_v3_serial_with_nequick_g_arithmetic,
                        (sp3, batch_rows.as_ptr(), 1),
                        (out)
                    )
                },
                batch,
            )
        }),
        engine: Box::new(engine_batch),
    });
    cases.push(Case {
        name: "sidereon_fde_solve_spp_v2",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_fde_solve_spp_v2,
                        sidereon_fde_solve_spp_v2_with_nequick_g_arithmetic,
                        (sp3, c, fde),
                        (out)
                    )
                },
                |solution: &SidereonFdeSolution| solution_bits(&solution.solution),
            )
        }),
        engine: Box::new(move |arithmetic| engine_fde(source, inputs, arithmetic)),
    });
    cases.push(Case {
        name: "sidereon_robust_fde_solve_spp_v2",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_robust_fde_solve_spp_v2,
                        sidereon_robust_fde_solve_spp_v2_with_nequick_g_arithmetic,
                        (sp3, c, robust, fde),
                        (out)
                    )
                },
                |solution: &SidereonFdeSolution| solution_bits(&solution.solution),
            )
        }),
        engine: Box::new(move |arithmetic| engine_robust_fde(source, inputs, arithmetic)),
    });
    cases.push(Case {
        name: "sidereon_solve_spp_with_doppler_velocity_v3",
        call: Box::new(move |code| unsafe {
            take(
                |out| {
                    call!(
                        code,
                        sidereon_solve_spp_with_doppler_velocity_v3,
                        sidereon_solve_spp_with_doppler_velocity_v3_with_nequick_g_arithmetic,
                        (sp3, c, ptr::null(), 0, ptr::null()),
                        (out)
                    )
                },
                |solution: &SidereonSppDopplerSolution| solution_bits(&solution.receiver),
            )
        }),
        engine: Box::new(move |arithmetic| engine_doppler(source, inputs, arithmetic)),
    });
    cases.push(Case {
        name: "sidereon_solve_static_position_sp3_v3",
        call: Box::new(move |code| unsafe {
            let mut error = SidereonStaticPositionErrorKind::None;
            take(
                |out| {
                    call!(
                        code,
                        sidereon_solve_static_position_sp3_v3,
                        sidereon_solve_static_position_sp3_v3_with_nequick_g_arithmetic,
                        (sp3, epochs.as_ptr(), 1, ptr::null()),
                        (&mut error, out)
                    )
                },
                |solution: &SidereonStaticPositionSolution| static_bits(&solution.inner),
            )
        }),
        engine: Box::new(move |arithmetic| engine_static(source, inputs, arithmetic)),
    });
    run(cases);
}

/// Every RINEX solve, with `ai0` in the navigation header.
fn with_rinex_cases(
    ai0: &str,
    model: SidereonGalileoIonosphereModel,
    run: impl FnOnce(Vec<Case<'_>>),
) {
    let handle = broadcast(&NAV.replacen("2.8250e+01", ai0, 1));
    let mut obs = ptr::null_mut();
    let status = unsafe { sidereon_rinex_obs_parse(OBS.as_ptr(), OBS.len(), &mut obs) };
    assert_eq!(status, SidereonStatus::Ok);
    let obs = unsafe { Box::from_raw(obs) };
    let mut v3 = std::mem::MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_rinex_spp_options_v3_init(v3.as_mut_ptr()),
            SidereonStatus::Ok
        );
    }
    let mut v2 = sidereon_rinex_spp_options_v2_default();
    let mut v3: SidereonRinexSppOptionsV3 = unsafe { v3.assume_init() };
    v2.galileo_ionosphere = model as u32;
    v3.base.galileo_ionosphere = model as u32;
    let core_model = match model {
        SidereonGalileoIonosphereModel::GpsKlobuchar => GalileoIonosphereModel::GpsKlobuchar,
        SidereonGalileoIonosphereModel::NequickG => GalileoIonosphereModel::NequickG,
        SidereonGalileoIonosphereModel::Broadcast => GalileoIonosphereModel::Broadcast,
    };
    let reference = source_ref(handle.as_ref(), sidereon_ephemeris_source_ref_broadcast);
    let options = RinexSppOptions::default_for(&obs.inner)
        .expect("default signals")
        .with_galileo_ionosphere(core_model);
    let (broadcast, obs, reference, options) =
        (handle.as_ref(), obs.as_ref(), &reference, &options);
    let (v2, v3) = (&v2, &v3);
    let mut assembled = ptr::null_mut();
    let status =
        unsafe { sidereon_spp_inputs_from_rinex_obs_v2(obs, broadcast, v2, &mut assembled) };
    assert_eq!(status, SidereonStatus::Ok);
    let assembled = unsafe { Box::from_raw(assembled) };
    let assembled = assembled.as_ref();
    // The engine's choice is a model of the options.
    let engine = move |arithmetic: Option<NequickGArithmetic>| {
        let mut options = options.clone();
        if core_model != GalileoIonosphereModel::GpsKlobuchar
            && arithmetic == Some(NequickGArithmetic::Fast)
        {
            options.galileo_ionosphere = GalileoIonosphereModel::NequickGFast;
        }
        rinex_bits(
            &sidereon::solve_spp_from_rinex_obs(
                broadcast.inner.as_ref(),
                &obs.inner,
                &options,
                false,
                SolvePolicy::default(),
            )
            .expect("engine solve"),
        )
    };
    fn bits(solutions: &SidereonRinexSppSolutions) -> Bits {
        rinex_bits(&solutions.inner)
    }
    macro_rules! rinex_case {
        ($name:literal, $base:ident, $coded:ident, $source:expr, $options:expr) => {
            Case {
                name: $name,
                call: Box::new(move |code| unsafe {
                    take(
                        |out| {
                            call!(
                                code,
                                $base,
                                $coded,
                                ($source, obs, $options, false, ptr::null()),
                                (out)
                            )
                        },
                        bits,
                    )
                }),
                engine: Box::new(engine.clone()),
            }
        };
    }
    run(vec![
        rinex_case!(
            "sidereon_solve_spp_from_rinex_obs_v2",
            sidereon_solve_spp_from_rinex_obs_v2,
            sidereon_solve_spp_from_rinex_obs_v2_with_nequick_g_arithmetic,
            broadcast,
            v2
        ),
        rinex_case!(
            "sidereon_solve_spp_from_rinex_obs_v3",
            sidereon_solve_spp_from_rinex_obs_v3,
            sidereon_solve_spp_from_rinex_obs_v3_with_nequick_g_arithmetic,
            broadcast,
            v3
        ),
        rinex_case!(
            "sidereon_solve_spp_from_rinex_obs_with_source_v2",
            sidereon_solve_spp_from_rinex_obs_with_source_v2,
            sidereon_solve_spp_from_rinex_obs_with_source_v2_with_nequick_g_arithmetic,
            reference,
            v2
        ),
        rinex_case!(
            "sidereon_solve_spp_from_rinex_obs_with_source_v3",
            sidereon_solve_spp_from_rinex_obs_with_source_v3,
            sidereon_solve_spp_from_rinex_obs_with_source_v3_with_nequick_g_arithmetic,
            reference,
            v3
        ),
        Case {
            name: "sidereon_rinex_spp_inputs_solve",
            call: Box::new(move |code| unsafe {
                take(
                    |out| {
                        call!(
                            code,
                            sidereon_rinex_spp_inputs_solve,
                            sidereon_rinex_spp_inputs_solve_with_nequick_g_arithmetic,
                            (assembled, broadcast, false, ptr::null()),
                            (out)
                        )
                    },
                    bits,
                )
            }),
            engine: Box::new(engine),
        },
    ]);
}

#[test]
fn broadcast_solves_take_the_arithmetic() {
    let epoch = Epoch::new(AI0);
    assert_eq!(epoch.tokens.len(), epoch.rows.len());
    with_broadcast_cases(&epoch, |cases| cases.iter().for_each(check));
}

#[test]
fn sp3_solves_take_the_arithmetic() {
    let epoch = Epoch::new(AI0);
    with_sp3_cases(&epoch, |cases| cases.iter().for_each(check));
}

#[test]
fn rinex_solves_take_the_arithmetic() {
    for model in [
        SidereonGalileoIonosphereModel::NequickG,
        SidereonGalileoIonosphereModel::Broadcast,
    ] {
        with_rinex_cases(NAV_AI0, model, |cases| cases.iter().for_each(check));
    }
}

/// Without NeQuick-G in the options the fast code is refused, as an unknown one is.
#[test]
fn rinex_solves_with_klobuchar_refuse_the_fast_arithmetic() {
    with_rinex_cases(
        NAV_AI0,
        SidereonGalileoIonosphereModel::GpsKlobuchar,
        |cases| {
            for case in &cases {
                let expected = Ok((case.engine)(None));
                for code in [None, Some(EXACT)] {
                    assert_eq!((case.call)(code), expected, "{}", case.name);
                }
                for code in [Some(FAST), Some(2)] {
                    assert_eq!((case.call)(code), Err(SidereonStatus::InvalidArgument));
                }
            }
        },
    );
}

/// Coefficients that only a frame states hold from its time of transmission on. The solve
/// at an exact epoch looks them up at that epoch, whatever t_rx_j2000_s says.
#[test]
fn an_exact_epoch_decides_which_coefficients_a_solve_has() {
    use crate::time::{sidereon_exact_epoch_free, sidereon_exact_epoch_from_civil};
    use sidereon_core::astro::time::civil::j2000_seconds;
    let mixed = crate::rinex_nav_file_tests::mixed_text();
    let without_header_set: String = mixed
        .lines()
        .filter(|line| !line.starts_with("GAL "))
        .flat_map(|line| [line, "\n"])
        .collect();
    let nav = broadcast(&without_header_set);
    let source = source_ref(&*nav, sidereon_ephemeris_source_ref_broadcast);
    let at = |hour| j2000_seconds(2026, 6, 29, hour, 0, 0.0);
    let epoch = Epoch::new(NAV_AI0.trim().parse().unwrap());
    let mut inputs = epoch.c_inputs();
    inputs.galileo_nequick.present = false;
    let mut solve = |exact_hour, t_rx_j2000_s| unsafe {
        inputs.base.base.t_rx_j2000_s = t_rx_j2000_s;
        let mut exact = ptr::null_mut();
        assert_eq!(
            sidereon_exact_epoch_from_civil(2026, 6, 29, exact_hour, 0, 0.0, &mut exact),
            SidereonStatus::Ok
        );
        let mut out = ptr::null_mut();
        let status = sidereon_solve_spp_v3_at_exact_epoch_with_nequick_g_arithmetic(
            &source, &inputs, exact, FAST, &mut out,
        );
        // The product has too few satellites for a position.
        assert_ne!(status, SidereonStatus::Ok);
        sidereon_exact_epoch_free(exact);
        crate::source_positioning_tests::last_message()
            .contains("nothing corrects the ionosphere with NeQuick-G")
    };
    // The frame was sent at 03:00.
    assert!(!solve(4, 0.0));
    assert!(!solve(4, at(4)));
    assert!(solve(1, at(4)));
}
