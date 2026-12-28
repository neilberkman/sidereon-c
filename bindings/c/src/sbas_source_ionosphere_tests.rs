//! Solves over an SBAS-corrected source take the ionosphere grid of the GEO where their
//! inputs state no ionosphere, as they take the grid that the inputs state.

use super::*;
use crate::broadcast::*;
use crate::ephemeris_source::*;
use crate::estimation_strategy::*;
use crate::fde::*;
use crate::ionex::SidereonNequickGArithmetic;
use crate::positioning_source::*;
use crate::rinex::SidereonRinexObs;
use crate::sbas::*;
use crate::solve::*;
use crate::solve_defaults::*;
use crate::source_positioning_tests::{last_message, taken, text};
use crate::spp::*;
use crate::static_positioning::*;
use sidereon_core::astro::time::{
    instant_from_j2000_seconds, instant_to_gnss_week_tow, ExactEpoch,
};
use sidereon_core::positioning::{AppliedIonosphere, ReceiverSolution};
use sidereon_core::sbas::{
    SbasCorrectionStore, SbasIgpDelay, SbasIgpMask, SbasIonoDelays, SbasMessage, SpareBits,
};
use std::fmt::Debug;
use std::mem::MaybeUninit;

const NAV: &str = include_str!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
const OBS: &str = include_str!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
const SP3: &[u8] = include_bytes!("../tests/fixtures/sp3/made_up_day_20201770000_01D_05M.sp3");
const GEO: &CStr = c"S23";
const EXACT: u32 = SidereonNequickGArithmetic::Exact as u32;
const FAST: u32 = SidereonNequickGArithmetic::Fast as u32;

pub(super) fn filled<T>(init: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut value = MaybeUninit::zeroed();
    assert_eq!(
        init(value.as_mut_ptr()),
        SidereonStatus::Ok,
        "{}",
        last_message()
    );
    unsafe { value.assume_init() }
}

/// A store with the delay messages of the bands around Denmark, sent at `t_j2000_s`: 6 m
/// at every point.
pub(super) fn store(t_j2000_s: f64) -> SidereonSbasCorrectionStore {
    let epoch = instant_from_j2000_seconds(TimeScale::Gpst, t_j2000_s)
        .and_then(instant_to_gnss_week_tow)
        .unwrap();
    let geo = GEO.to_str().unwrap().parse().unwrap();
    let mut inner = SbasCorrectionStore::new();
    let mut ingest = |message| inner.ingest(&message, geo, epoch).unwrap();
    for band_number in [3, 4, 5, 9] {
        let points = if band_number == 9 { 192 } else { 201 };
        ingest(SbasMessage::IgpMask(SbasIgpMask {
            preamble: 0x53,
            band_number,
            iodi: 1,
            mask: std::array::from_fn(|index| index < points),
            reserved: SpareBits(vec![(0, 4), (0, 1)]),
        }));
        for block_id in 0..14 {
            ingest(SbasMessage::IonoDelays(SbasIonoDelays {
                preamble: 0x53,
                band_number,
                block_id,
                iodi: 1,
                entries: std::array::from_fn(|_| SbasIgpDelay {
                    vertical_delay: 48,
                    givei: 5,
                }),
                reserved: SpareBits(vec![(0, 7)]),
            }));
        }
    }
    SidereonSbasCorrectionStore { inner }
}

pub(super) struct Scene {
    broadcast: *mut SidereonBroadcastEphemeris,
    obs: SidereonRinexObs,
    /// Epochs assembled over the navigation product, with its coefficients.
    assembled: *mut SidereonRinexSppInputs,
    /// The receive time of the first epoch.
    t: f64,
}

impl Scene {
    pub(super) fn new() -> Self {
        let obs = SidereonRinexObs {
            inner: RinexObs::parse(OBS).expect("observation file"),
        };
        unsafe {
            let broadcast =
                filled(|out| sidereon_broadcast_ephemeris_parse_nav(NAV.as_ptr(), NAV.len(), out));
            let assembled = filled(|out| {
                sidereon_spp_inputs_from_rinex_obs_v2(&obs, broadcast, ptr::null(), out)
            });
            let mut scene = Self {
                broadcast,
                obs,
                assembled,
                t: 0.0,
            };
            scene.t = scene.with_sets(0).base.base.t_rx_j2000_s;
            scene
        }
    }

    fn with_sets(&self, index: usize) -> SidereonSppInputsV3 {
        filled(|out| unsafe {
            sidereon_rinex_spp_inputs_epoch_inputs_v3(self.assembled, index, out)
        })
    }

    /// The inputs of an epoch without coefficients.
    pub(super) fn unstated(&self, index: usize) -> SidereonSppInputsV3 {
        let mut inputs = self.with_sets(index);
        inputs.base.base.klobuchar_alpha = [0.0; 4];
        inputs.base.base.klobuchar_beta = [0.0; 4];
        inputs.base.beidou_klobuchar_enabled = false;
        inputs.galileo_nequick.present = false;
        inputs
    }

    pub(super) fn corrected(
        &self,
        store: &SidereonSbasCorrectionStore,
    ) -> SidereonEphemerisSourceRef {
        filled(|out| unsafe {
            sidereon_ephemeris_source_ref_sbas(
                self.broadcast,
                store,
                GEO.as_ptr(),
                SidereonSbasSolveMode::MixedAugmentation as u32,
                out,
            )
        })
    }

    pub(super) fn uncorrected(&self) -> SidereonEphemerisSourceRef {
        filled(|out| unsafe { sidereon_ephemeris_source_ref_broadcast(self.broadcast, out) })
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        unsafe {
            sidereon_rinex_spp_inputs_free(self.assembled);
            sidereon_broadcast_ephemeris_free(self.broadcast);
        }
    }
}

fn grid(store: &SidereonSbasCorrectionStore) -> *mut SidereonSbasIonoGrid {
    let mut present = false;
    let grid = filled(|out| unsafe {
        sidereon_sbas_store_iono_grid(store, GEO.as_ptr(), &mut present, out)
    });
    assert!(present);
    grid
}

fn only_grid(solution: &ReceiverSolution) -> bool {
    let models = &solution.ionosphere_models;
    !models.is_empty()
        && models
            .iter()
            .all(|(_, model)| *model == AppliedIonosphere::SbasGrid)
}

/// The text of what a call hands out.
unsafe fn solved<H>(
    call: impl FnOnce(*mut *mut H) -> SidereonStatus,
    shown: impl FnOnce(&H) -> String,
) -> String {
    let mut out = ptr::null_mut();
    let status = call(&mut out);
    taken(status, out, shown)
}

fn debug<T: Debug>(value: &T) -> String {
    text(value)
}

fn refused(status: SidereonStatus, reason: &str) {
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert!(last_message().contains(reason), "{}", last_message());
}

/// Every solve over a reference gives the bits it gives for inputs that state the grid.
#[test]
fn every_solve_takes_the_grid_of_the_source() {
    let scene = Scene::new();
    let store = store(scene.t - 10.0);
    let source = scene.corrected(&store);
    let grid = grid(&store);
    let rows = [scene.unstated(0), scene.unstated(1)];
    let stated = rows.map(|mut row| {
        row.sbas_iono = grid;
        row
    });
    let same = |name: &str, run: &dyn Fn(&[SidereonSppInputsV3; 2]) -> String| {
        let found = run(&rows);
        assert_eq!(found, run(&stated), "{name}");
        assert!(found.contains("SbasGrid"), "{name}");
    };
    let receiver = |out: &SidereonSppSolution| {
        assert!(only_grid(&out.inner));
        debug(&out.inner)
    };
    unsafe {
        same("solve", &|rows| {
            solved(
                |out| sidereon_solve_spp_v3(&source, &rows[0], out),
                receiver,
            )
        });
        let epoch = SidereonExactEpoch {
            inner: ExactEpoch::from_j2000_seconds(scene.t).unwrap(),
        };
        same("exact epoch", &|rows| {
            solved(
                |out| sidereon_solve_spp_v3_at_exact_epoch(&source, &rows[0], &epoch, out),
                receiver,
            )
        });
        let base = &rows[0].base.base;
        let codes: Vec<_> = slice::from_raw_parts(base.observations, base.observation_count)
            .iter()
            .map(|row| SidereonSppPlacementPseudorange {
                satellite: row.sat_id,
                pseudorange_m: row.pseudorange_m,
            })
            .collect();
        let placement = SidereonSppPlacementOptionsV1 {
            pseudoranges: codes.as_ptr(),
            count: codes.len(),
            beidou_if_bias_corrected: 0,
        };
        same("placement codes", &|rows| {
            solved(
                |out| {
                    sidereon_solve_spp_with_placement_pseudoranges(
                        &source, &rows[0], &placement, out,
                    )
                },
                receiver,
            )
        });
        let strategy: SidereonEstimationStrategy = filled(|out| {
            sidereon_estimation_strategy_reference(SidereonEstimationTechnique::Spp as u32, out)
        });
        let recipe: SidereonEstimationRecipe =
            filled(|out| sidereon_estimation_strategy_recipe(&strategy, out));
        same("solver", &|rows| {
            solved(
                |out| sidereon_solve_spp_with_solver(&source, &rows[0], recipe.solver, EXACT, out),
                receiver,
            )
        });
        same("strategy", &|rows| {
            solved(
                |out| sidereon_solve_spp_with_strategy(&source, &rows[0], &strategy, EXACT, out),
                receiver,
            )
        });
        same("velocity", &|rows| {
            solved(
                |out| {
                    sidereon_solve_spp_with_doppler_velocity_with_source(
                        &source,
                        &rows[0],
                        ptr::null(),
                        0,
                        ptr::null(),
                        EXACT,
                        out,
                    )
                },
                |out: &SidereonSppDopplerSolution| debug(&out.receiver),
            )
        });
        for parallel in [false, true] {
            same("batch", &|rows| {
                solved(
                    |out| {
                        sidereon_solve_spp_batch_with_source(
                            &source,
                            rows.as_ptr(),
                            2,
                            true,
                            &rows[0].base.policy,
                            EXACT,
                            parallel,
                            out,
                        )
                    },
                    |out: &SidereonSppBatch| {
                        out.inner
                            .iter()
                            .map(|row| match row {
                                Ok(row) => debug(row),
                                Err(_) => panic!("solved row"),
                            })
                            .collect()
                    },
                )
            });
        }
        let options = filled(|out| sidereon_fde_options_init(out));
        let robust = rows[0].base.robust;
        same("fault detection", &|rows| {
            solved(
                |out| sidereon_fde_solve_with_source(&source, &rows[0], &options, out),
                |out: &SidereonFdeSolution| debug(&out.solution),
            )
        });
        same("robust fault detection", &|rows| {
            solved(
                |out| {
                    sidereon_robust_fde_solve_with_source(&source, &rows[0], &robust, &options, out)
                },
                |out: &SidereonFdeSolution| debug(&out.solution),
            )
        });
        let subproblem = crate::trls::sidereon_trust_region_subproblem_default() as u32;
        let fixed = |rows: &[SidereonSppInputsV3; 2], arithmetic, out| {
            let epochs = rows.map(|inputs| {
                let mut epoch = filled(|out| sidereon_static_position_epoch_v3_init(out));
                epoch.inputs = inputs;
                epoch
            });
            sidereon_solve_static_position_with_source(
                &source,
                epochs.as_ptr(),
                2,
                ptr::null(),
                arithmetic,
                subproblem,
                &mut SidereonStaticPositionErrorKind::None,
                out,
            )
        };
        let static_text = |rows: &[SidereonSppInputsV3; 2]| {
            solved(
                |out| fixed(rows, EXACT, out),
                |out: &SidereonStaticPositionSolution| debug(&out.inner),
            )
        };
        assert_eq!(static_text(&rows), static_text(&stated));
        let mut none = ptr::null_mut();
        refused(fixed(&rows, FAST, &mut none), "nequick_g_arithmetic");
        same("the broadcast solve of a fallback", &|rows| {
            let mut out = ptr::null_mut();
            let status = sidereon_solve_with_fallback_with_source(
                ptr::null(),
                0,
                &source,
                &rows[0],
                ptr::null(),
                &mut out,
            );
            assert_eq!(status, SidereonFallbackStatus::Ok, "{}", last_message());
            let found = debug(&(*out).solution);
            sidereon_sourced_solution_free(out);
            found
        });
        sidereon_sbas_iono_grid_free(grid);
    }
}

/// What the inputs state goes before the grid, except in sidereon_sbas_solve_broadcast,
/// and a grid too old for the store is not taken.
#[test]
fn stated_coefficients_and_an_old_grid_leave_the_broadcast_models() {
    let scene = Scene::new();
    let fresh = store(scene.t - 360.0);
    let old = store(scene.t - 361.0);
    let [source, expired] = [&fresh, &old].map(|store| scene.corrected(store));
    let solve = |source: &SidereonEphemerisSourceRef, inputs: &SidereonSppInputsV3| unsafe {
        let mut taken_grid = false;
        let found = solved(
            |out| sidereon_solve_spp_v3(source, inputs, out),
            |out: &SidereonSppSolution| {
                taken_grid = only_grid(&out.inner);
                debug(&out.inner)
            },
        );
        (taken_grid, found)
    };
    let unstated = scene.unstated(0);
    let sets = scene.with_sets(0);
    assert!(solve(&source, &unstated).0);
    assert!(!solve(&expired, &unstated).0);

    let mut klobuchar = unstated;
    klobuchar.base.base.klobuchar_alpha = sets.base.base.klobuchar_alpha;
    klobuchar.base.base.klobuchar_beta = sets.base.base.klobuchar_beta;
    let mut beidou = unstated;
    beidou.base.beidou_klobuchar_enabled = true;
    beidou.base.beidou_klobuchar_alpha = [1.0e-8, 0.0, 0.0, 0.0];
    beidou.base.beidou_klobuchar_beta = [9.0e4, 0.0, 0.0, 0.0];
    let mut gps_for_galileo = unstated;
    gps_for_galileo.galileo_nequick =
        filled(|out| unsafe { sidereon_galileo_nequick_use_gps_klobuchar(out) });
    let mut off = unstated;
    off.base.base.ionosphere = false;
    for stated in [klobuchar, beidou, gps_for_galileo, off] {
        let found = solve(&source, &stated);
        assert!(!found.0);
        // As with a grid that is not usable.
        assert_eq!(found, solve(&expired, &stated));
    }
    // A BeiDou set of eight zeros is none.
    let mut zeros = unstated;
    zeros.base.beidou_klobuchar_enabled = true;
    zeros.base.beidou_klobuchar_alpha = [0.0; 4];
    zeros.base.beidou_klobuchar_beta = [0.0; 4];
    assert!(solve(&source, &zeros).0);

    // The calls with a store put the grid before the stated coefficients.
    let direct = unsafe {
        solved(
            |out| {
                sidereon_sbas_solve_broadcast(
                    scene.broadcast,
                    &fresh,
                    GEO.as_ptr(),
                    SidereonSbasSolveMode::MixedAugmentation as u32,
                    &klobuchar.base.base,
                    out,
                )
            },
            |out: &SidereonSppSolution| {
                assert!(only_grid(&out.inner));
                String::new()
            },
        )
    };
    assert!(direct.is_empty());
}

/// The fast arithmetic of NeQuick-G is refused where the grid corrects every satellite.
#[test]
fn the_fast_arithmetic_is_unused_beside_the_grid() {
    let scene = Scene::new();
    let fresh = store(scene.t - 10.0);
    let old = store(scene.t - 361.0);
    let [source, expired] = [&fresh, &old].map(|store| scene.corrected(store));
    let unstated = scene.unstated(0);
    let sets = scene.with_sets(0);
    assert!(sets.galileo_nequick.present);
    unsafe {
        let mut out = ptr::null_mut();
        refused(
            sidereon_solve_spp_v3_with_nequick_g_arithmetic(&source, &unstated, FAST, &mut out),
            "nequick_g_arithmetic",
        );
        assert!(out.is_null());
        for (source, inputs) in [(&expired, &unstated), (&source, &sets)] {
            solved(
                |out| sidereon_solve_spp_v3_with_nequick_g_arithmetic(source, inputs, FAST, out),
                |out: &SidereonSppSolution| {
                    assert!(!only_grid(&out.inner));
                    String::new()
                },
            );
        }

        // The precise solve of a fallback takes the coefficients of the product.
        let sp3 = crate::sp3::SidereonSp3::new(Sp3::parse(SP3).expect("SP3 product"));
        let products = [ptr::from_ref(&sp3)];
        let mut options = filled(|out| sidereon_fallback_options_init(out));
        options.nequick_g_arithmetic = FAST;
        let fallback = |source: &SidereonEphemerisSourceRef, count| {
            let mut out = ptr::null_mut();
            let status = sidereon_solve_with_fallback_with_source(
                products.as_ptr(),
                count,
                source,
                &unstated,
                &options,
                &mut out,
            );
            if status != SidereonFallbackStatus::Ok {
                assert!(out.is_null());
                return Err(last_message());
            }
            assert_eq!((*out).source.is_precise(), count == 1);
            let found = debug(&(*out).solution);
            sidereon_sourced_solution_free(out);
            Ok(found)
        };
        let precise = fallback(&source, 1).unwrap();
        assert!(!precise.contains("SbasGrid"));
        assert_eq!(precise, fallback(&scene.uncorrected(), 1).unwrap());
        assert!(fallback(&source, 0)
            .unwrap_err()
            .contains("nequick_g_arithmetic"));
        assert!(fallback(&expired, 0).is_ok());

        // A row assembled over the source states the grid, which corrects either solve. The
        // same row without it goes to the precise solve alone.
        let assembled = filled(|out| {
            sidereon_spp_inputs_from_rinex_obs_with_source(&scene.obs, &source, ptr::null(), out)
        });
        let row = filled(|out| sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 0, out));
        assert!(!row.sbas_iono.is_null());
        let mut plain = row;
        plain.sbas_iono = ptr::null();
        let mut options = filled(|out| sidereon_fallback_options_init(out));
        let mut solve = |inputs: &SidereonSppInputsV3, broadcast, count| {
            options.broadcast_inputs = broadcast;
            let mut out = ptr::null_mut();
            let status = sidereon_solve_with_fallback_with_source(
                products.as_ptr(),
                count,
                &source,
                inputs,
                &options,
                &mut out,
            );
            assert_eq!(status, SidereonFallbackStatus::Ok, "{}", last_message());
            let grid = only_grid(&(*out).solution);
            sidereon_sourced_solution_free(out);
            grid
        };
        assert!(solve(&row, ptr::null(), 1));
        assert!(!solve(&plain, &row, 1));
        assert!(solve(&plain, &row, 0));
        sidereon_rinex_spp_inputs_free(assembled);
    }
}

/// Epochs assembled over the source hold its grid, and hand it out as a handle that
/// belongs to them.
#[test]
fn epochs_from_rinex_files_take_the_grid_of_the_source() {
    let scene = Scene::new();
    let store = store(scene.t - 10.0);
    let mut source = scene.corrected(&store);
    for context in [ptr::null(), scene.broadcast.cast_const()] {
        source.rinex_broadcast_context = context;
        unsafe {
            let assembled = filled(|out| {
                sidereon_spp_inputs_from_rinex_obs_with_source(
                    &scene.obs,
                    &source,
                    ptr::null(),
                    out,
                )
            });
            let row = filled(|out| sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 0, out));
            assert!(!row.sbas_iono.is_null());
            assert_eq!(
                Some(&(*row.sbas_iono).inner),
                (&(*assembled).inner)[0].inputs.sbas_iono.as_ref()
            );
            assert_eq!(row.base.base.klobuchar_alpha, [0.0; 4]);
            assert!(!row.galileo_nequick.present);
            let from_row = solved(
                |out| sidereon_solve_spp_v3(&source, &row, out),
                |out: &SidereonSppSolution| debug(&out.inner),
            );
            solved(
                |out| {
                    sidereon_solve_spp_from_rinex_obs_with_source(
                        &source,
                        &scene.obs,
                        ptr::null(),
                        row.base.base.with_geodetic,
                        ptr::null(),
                        out,
                    )
                },
                |out: &SidereonRinexSppSolutions| {
                    for epoch in &out.inner {
                        assert!(only_grid(epoch.solution.as_ref().unwrap()));
                    }
                    assert_eq!(debug(out.inner[0].solution.as_ref().unwrap()), from_row);
                    String::new()
                },
            );
            sidereon_rinex_spp_inputs_free(assembled);

            // Without the ionosphere no grid is assembled.
            let mut options: SidereonRinexSppOptions =
                filled(|out| sidereon_rinex_spp_options_init(out));
            options.ionosphere = false;
            let assembled = filled(|out| {
                sidereon_spp_inputs_from_rinex_obs_with_source(&scene.obs, &source, &options, out)
            });
            let row = filled(|out| sidereon_rinex_spp_inputs_epoch_inputs_v3(assembled, 0, out));
            assert!(row.sbas_iono.is_null());
            sidereon_rinex_spp_inputs_free(assembled);
        }
    }
}
