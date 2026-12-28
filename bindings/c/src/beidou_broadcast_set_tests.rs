//! Without stated BeiDou coefficients, a solve over a broadcast product takes the
//! set of the product.

use super::*;
use crate::broadcast::*;
use crate::solve::*;
use crate::spp::*;

const OBS: &str = include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
const NAV: &str = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
/// A set with a period of 4.6 days: at local midnight, the time of the
/// observations, sets with a period of about a day all give the same delay.
const SET: KlobucharCoeffs = KlobucharCoeffs {
    alpha: [2.0e-8, 0.0, 0.0, 0.0],
    beta: [4.0e5, 0.0, 0.0, 0.0],
};
const SET_LINES: &str = "\
BDSA   2.0000e-08  0.0000e+00  0.0000e+00  0.0000e+00       IONOSPHERIC CORR    
BDSB   4.0000e+05  0.0000e+00  0.0000e+00  0.0000e+00       IONOSPHERIC CORR    
";

const ZERO_LINES: &str = "\
BDSA   0.0000e+00  0.0000e+00  0.0000e+00  0.0000e+00       IONOSPHERIC CORR    
BDSB   0.0000e+00  0.0000e+00  0.0000e+00  0.0000e+00       IONOSPHERIC CORR    
";

/// The navigation file with `lines` before its GPS coefficients.
fn nav_with(lines: &str) -> String {
    let first = NAV.find("GPSA ").expect("GPSA line");
    format!("{}{lines}{}", &NAV[..first], &NAV[first..])
}

fn load(nav: &str) -> *mut SidereonBroadcastEphemeris {
    let mut product = ptr::null_mut();
    let status =
        unsafe { sidereon_broadcast_ephemeris_parse_nav(nav.as_ptr(), nav.len(), &mut product) };
    assert_eq!(status, SidereonStatus::Ok);
    product
}

fn position(status: SidereonStatus, solution: *mut SidereonSppSolution) -> [f64; 3] {
    assert_eq!(status, SidereonStatus::Ok);
    let mut position = [0.0; 3];
    unsafe {
        let status = sidereon_spp_solution_position(solution, position.as_mut_ptr(), 3);
        assert_eq!(status, SidereonStatus::Ok);
        assert!((*solution)
            .inner
            .used_sats
            .iter()
            .any(|sat| sat.system == sidereon_core::GnssSystem::BeiDou));
        sidereon_spp_solution_free(solution);
    }
    position
}

fn solve_base(product: *const SidereonBroadcastEphemeris, inputs: &SidereonSppInputs) -> [f64; 3] {
    let mut solution = ptr::null_mut();
    let status = unsafe { sidereon_solve_broadcast(product, inputs, &mut solution) };
    position(status, solution)
}

fn solve_stating(
    product: *const SidereonBroadcastEphemeris,
    mut inputs: SidereonSppInputsV2,
    set: Option<KlobucharCoeffs>,
) -> [f64; 3] {
    inputs.beidou_klobuchar_enabled = set.is_some();
    if let Some(set) = set {
        inputs.beidou_klobuchar_alpha = set.alpha;
        inputs.beidou_klobuchar_beta = set.beta;
    }
    let mut solution = ptr::null_mut();
    let status = unsafe {
        sidereon_solve_broadcast_with_models(product, &inputs, ptr::null(), &mut solution)
    };
    position(status, solution)
}

#[test]
fn a_broadcast_solve_takes_the_beidou_set_of_the_product_unless_one_is_stated() {
    let without = load(NAV);
    let with = load(&nav_with(SET_LINES));
    let zeros = load(&nav_with(ZERO_LINES));
    let obs = SidereonRinexObs {
        inner: RinexObs::parse(OBS).expect("observation file"),
    };
    let mut assembled = ptr::null_mut();
    let mut epoch = std::mem::MaybeUninit::uninit();
    let mut inputs = unsafe {
        let status =
            sidereon_spp_inputs_from_rinex_obs_v2(&obs, without, ptr::null(), &mut assembled);
        assert_eq!(status, SidereonStatus::Ok);
        let status = sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 0, epoch.as_mut_ptr());
        assert_eq!(status, SidereonStatus::Ok);
        epoch.assume_init().base
    };
    let assembled_rows = unsafe {
        std::slice::from_raw_parts(inputs.base.observations, inputs.base.observation_count)
    };
    let rows: Vec<_> = assembled_rows
        .iter()
        .filter(|row| {
            matches!(
                unsafe { std::ffi::CStr::from_ptr(row.sat_id) }.to_bytes()[0],
                b'G' | b'C'
            )
        })
        .map(|row| SidereonObservation {
            sat_id: row.sat_id,
            pseudorange_m: row.pseudorange_m,
        })
        .collect();
    inputs.base.observations = rows.as_ptr();
    inputs.base.observation_count = rows.len();
    inputs.base.ionosphere = true;
    // The engine's solve of the inputs, which state no BeiDou set.
    let engine = |inputs: &SidereonSppInputsV2| {
        let core =
            unsafe { crate::spp::build_spp_solve_inputs_with_models("test", inputs, ptr::null()) }
                .expect("inputs");
        assert_eq!(core.beidou_klobuchar, None);
        let solution = sidereon::solve_spp(
            unsafe { (*without).inner.as_ref() },
            &core,
            true,
            SolvePolicy::default(),
        )
        .expect("engine solve");
        solution.position.as_array()
    };

    let of_product = solve_stating(with, inputs, Some(SET));
    let of_gps = engine(&inputs);
    assert_ne!(of_product, of_gps);
    assert_eq!(solve_stating(with, inputs, None), of_product);
    assert_eq!(solve_base(with, &inputs.base), of_product);
    // A product without a set leaves BeiDou the GPS coefficients.
    assert_eq!(solve_stating(without, inputs, None), of_gps);
    assert_eq!(solve_base(without, &inputs.base), of_gps);
    // So does one with a set of zeros. At midnight all
    // of these sets give the same delay, so the ionosphere is that of midday.
    inputs.base.t_rx_second_of_day_s = 46_800.0;
    let of_gps = engine(&inputs);
    assert_eq!(solve_stating(without, inputs, None), of_gps);
    assert_eq!(solve_stating(zeros, inputs, None), of_gps);
    assert_eq!(solve_base(zeros, &inputs.base), of_gps);
    // Stated zeros state no set either.
    assert_eq!(
        solve_stating(zeros, inputs, Some(KlobucharCoeffs::UNSTATED)),
        of_gps
    );
    // Inputs assembled over it state no set either.
    for (product, stated) in [(zeros, false), (with, true)] {
        let mut assembled = ptr::null_mut();
        let mut epoch = std::mem::MaybeUninit::uninit();
        unsafe {
            let status =
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, product, ptr::null(), &mut assembled);
            assert_eq!(status, SidereonStatus::Ok);
            let status =
                sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 0, epoch.as_mut_ptr());
            assert_eq!(status, SidereonStatus::Ok);
            assert_eq!(epoch.assume_init().base.beidou_klobuchar_enabled, stated);
            sidereon_rinex_spp_inputs_free(assembled);
        }
    }

    unsafe {
        sidereon_rinex_spp_inputs_free(assembled);
        sidereon_broadcast_ephemeris_free(with);
        sidereon_broadcast_ephemeris_free(without);
        sidereon_broadcast_ephemeris_free(zeros);
    }
}

#[test]
fn a_klobuchar_set_of_zeros_in_a_file_is_not_present() {
    let read = |nav: &str| unsafe {
        let mut parsed = empty_iono_corrections();
        let status = crate::rinex::sidereon_parse_rinex_iono_corrections(
            nav.as_ptr(),
            nav.len(),
            &mut parsed,
        );
        assert_eq!(status, SidereonStatus::Ok);
        let product = load(nav);
        let mut held = empty_iono_corrections();
        let status = sidereon_broadcast_ephemeris_iono_corrections(product, &mut held);
        assert_eq!(status, SidereonStatus::Ok);
        sidereon_broadcast_ephemeris_free(product);
        assert_eq!(held.beidou.present, parsed.beidou.present);
        assert_eq!(held.beidou.alpha, parsed.beidou.alpha);
        assert!(parsed.gps.present && held.gps.present);
        parsed.beidou
    };
    assert!(!read(&nav_with(ZERO_LINES)).present);
    let set = read(&nav_with(SET_LINES));
    assert!(set.present);
    assert_eq!((set.alpha, set.beta), (SET.alpha, SET.beta));
}
