//! A stated field that the chosen mode does not read is refused by name.

use super::*;
use crate::option_defaults::*;
use crate::ppp::*;
use crate::rtk::*;
use crate::signal::*;
use crate::solve::*;
use crate::sp3::*;
use crate::spp::*;
use crate::tropo::*;

unsafe fn init<T>(function: unsafe extern "C" fn(*mut T) -> SidereonStatus) -> T {
    let mut out = std::mem::MaybeUninit::uninit();
    assert_eq!(function(out.as_mut_ptr()), SidereonStatus::Ok);
    out.assume_init()
}

fn last_error() -> String {
    let mut message = [0u8; 512];
    let length = unsafe { sidereon_last_error_message(message.as_mut_ptr().cast(), message.len()) };
    String::from_utf8(message[..length].to_vec()).expect("UTF-8 message")
}

#[track_caller]
fn refused<T>(result: Result<T, SidereonStatus>, field: &str) {
    assert_eq!(result.err(), Some(SidereonStatus::InvalidArgument));
    let message = last_error();
    assert!(message.contains(field), "{message}");
}

#[test]
fn single_point_inputs() {
    unsafe {
        let mut inputs = init(sidereon_spp_inputs_v3_init);
        inputs.base.base.troposphere = true;
        inputs.base.base.pressure_hpa = 990.0;
        inputs.base.base.temperature_k = 280.0;
        inputs.base.base.relative_humidity = 0.4;
        assert!(build_spp_solve_inputs_v3("test", &inputs).is_ok());
        inputs.models.troposphere_model = SidereonTroposphereModel::Rtklib as u32;
        refused(build_spp_solve_inputs_v3("test", &inputs), "pressure_hpa");
        // Without the correction the weather and the model have no use at all.
        inputs.base.base.troposphere = false;
        assert!(build_spp_solve_inputs_v3("test", &inputs).is_ok());

        inputs.base.base.ionosphere = true;
        let fast = NequickGArithmetic::Fast;
        let klobuchar = build_spp_solve_inputs_v3("test", &inputs).expect("valid inputs");
        refused(
            reject_unused_nequick_g_arithmetic("test", fast, [&klobuchar]),
            "nequick_g_arithmetic",
        );
        inputs.galileo_nequick.present = true;
        inputs.galileo_nequick.ai0 = 60.0;
        let nequick = build_spp_solve_inputs_v3("test", &inputs).expect("valid inputs");
        // One solve of several that reads it is enough.
        assert!(reject_unused_nequick_g_arithmetic("test", fast, [&klobuchar, &nequick]).is_ok());
    }
}

/// The init functions state no weather. The sea-level values are stated ones.
#[test]
fn stated_weather() {
    use sidereon_core::atmosphere::troposphere::Met;
    unsafe {
        let sea_level = init(sidereon_met_init);
        assert_eq!(
            [
                sea_level.pressure_hpa,
                sea_level.temperature_k,
                sea_level.relative_humidity
            ],
            [1013.25, 288.15, 0.5]
        );

        let mut inputs = init(sidereon_spp_inputs_v3_init);
        inputs.base.base.troposphere = true;
        inputs.models.troposphere_model = SidereonTroposphereModel::Rtklib as u32;
        let built = build_spp_solve_inputs_v3("test", &inputs).expect("no weather");
        assert_eq!(built.met, SurfaceMet::UNSTATED);
        inputs.base.base.pressure_hpa = sea_level.pressure_hpa;
        inputs.base.base.temperature_k = sea_level.temperature_k;
        inputs.base.base.relative_humidity = sea_level.relative_humidity;
        refused(build_spp_solve_inputs_v3("test", &inputs), "pressure_hpa");
        inputs.models.troposphere_model = SidereonTroposphereModel::SaastamoinenNiell as u32;
        let built = build_spp_solve_inputs_v3("test", &inputs).expect("sea-level weather");
        assert_eq!(built.met, SurfaceMet::STANDARD_SEA_LEVEL);

        let mut tropo = init(sidereon_ppp_float_config_init).tropo;
        tropo.enabled = true;
        let built = ppp_tropo_from_c("test", &tropo).expect("no weather");
        assert_eq!(built.met, Met::UNSTATED);
        tropo.pressure_hpa = 1013.25;
        assert_eq!(
            ppp_tropo_from_c("test", &tropo).err(),
            Some(SidereonStatus::InvalidArgument)
        );
        tropo.temperature_k = 288.15;
        tropo.relative_humidity = 0.5;
        let built = ppp_tropo_from_c("test", &tropo).expect("sea-level weather");
        assert_eq!(built.met, Met::STANDARD_SEA_LEVEL);
    }
}

#[test]
fn rtk_configurations() {
    let config = default_rtk_static_arc_config();
    assert!(rtk_static_arc_config_from_c("test", &config).is_ok());
    let mut zeros = config;
    zeros.arc.baseline_prior_sigma_m = 0.0;
    zeros.arc.update_options.ratio_threshold = 0.0;
    assert!(rtk_static_arc_config_from_c("test", &zeros).is_ok());

    let mut changed = config;
    changed.arc.update_options.ratio_threshold = 2.5;
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "update_options.ratio_threshold",
    );
    changed = config;
    changed.arc.ambiguity_prior_sigma_m = 12.0;
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "ambiguity_prior_sigma_m",
    );
    changed = config;
    changed.fixed_options.partial_ambiguity_resolution = false;
    changed.fixed_options.partial_min_ambiguities += 1;
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "partial_min_ambiguities",
    );
    changed = config;
    changed.arc.reference_satellite = c"G01".as_ptr();
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "reference_satellite",
    );
    changed = config;
    changed.arc.model.stochastic = SidereonRtkStochasticModel::Rtklib as u32;
    assert!(rtk_static_arc_config_from_c("test", &changed).is_ok());
    changed.arc.model.elevation_weighting = true;
    refused(
        rtk_static_arc_config_from_c("test", &changed),
        "elevation_weighting",
    );
}

#[test]
fn ppp_configurations() {
    unsafe {
        let mut config = init(sidereon_ppp_float_config_init);
        config.tropo.enabled = true;
        config.tropo.estimate_ztd = true;
        config.options.ztd_tolerance_m = 5e-5;
        assert!(ppp_float_config_from_c("test", &config).is_ok());
        config.tropo.estimate_ztd = false;
        refused(
            ppp_float_config_from_c("test", &config),
            "options.ztd_tolerance_m",
        );
        config.options.ztd_tolerance_m = 0.0;
        config.tropo.enabled = false;
        config.tropo.estimate_ztd = true;
        refused(
            ppp_float_config_from_c("test", &config),
            "tropo.estimate_ztd",
        );

        let mut start = init(sidereon_ppp_auto_init_options_v2_init);
        start.base.spp_troposphere = true;
        start.base.spp_initial_guess = [1.0, 2.0, 3.0, 0.0];
        start.spp_policy.coarse_search_enabled = true;
        start.spp_policy.coarse_search_seeds = 8;
        assert!(ppp_auto_init_options_v2_from_c("test", &start).is_ok());
        start.base.has_initial_guess = true;
        refused(
            ppp_auto_init_options_v2_from_c("test", &start),
            "spp_initial_guess",
        );
        start.base.spp_initial_guess = [0.0; 4];
        refused(
            ppp_auto_init_options_v2_from_c("test", &start),
            "spp_troposphere",
        );
        start.base.spp_troposphere = false;
        refused(
            ppp_auto_init_options_v2_from_c("test", &start),
            "spp_policy",
        );
        start.spp_policy = init(sidereon_spp_solve_policy_init);
        assert!(ppp_auto_init_options_v2_from_c("test", &start).is_ok());
    }
}

#[test]
fn merge_and_lambert_options() {
    unsafe {
        let mut merge = init(sidereon_sp3_merge_options_init);
        assert!(sp3_merge_options_from_c("test", &merge).is_ok());
        merge.precedence_scope = SidereonSp3MergePrecedenceScope::SatelliteArc as u32;
        refused(sp3_merge_options_from_c("test", &merge), "precedence_scope");
        merge.combine = SidereonSp3MergeCombine::Precedence as u32;
        assert!(sp3_merge_options_from_c("test", &merge).is_ok());

        let (r1, r2) = ([7000.0, 0.0, 0.0], [0.0, 7000.0, 0.0]);
        let v1 = [0.0, 7.5, 0.0];
        let solve = |de, nrev| {
            let (mut a, mut b) = ([0.0; 3], [0.0; 3]);
            crate::orbit::sidereon_lambert_battin(
                r1.as_ptr(),
                r2.as_ptr(),
                v1.as_ptr(),
                0,
                de,
                nrev,
                1500.0,
                a.as_mut_ptr(),
                b.as_mut_ptr(),
            )
        };
        assert_eq!(solve(0, 0), SidereonStatus::Ok);
        assert_eq!(solve(1, 0), SidereonStatus::InvalidArgument);
    }
}

/// A count that no memory holds is an invalid argument and takes no memory.
#[test]
fn replica_count_beyond_memory() {
    unsafe {
        let mut options = init(sidereon_replica_options_init);
        options.sample_rate_hz = 2.046e6;
        options.num_samples = usize::MAX;
        let (mut written, mut required) = (7, 7);
        let status =
            sidereon_signal_replica(1, &options, ptr::null_mut(), 0, &mut written, &mut required);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!((written, required), (0, 0));
    }
}
