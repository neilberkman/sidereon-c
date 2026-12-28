//! Closest approaches and collision probabilities between satellite handles, and
//! screening of state vectors.

use super::*;
use crate::engine_error::engine_error_operation_boundary;
use crate::geometry_source::write_list;
use crate::tca::*;
use crate::tle::SidereonSgp4Satellite;
use sidereon_core::astro::tca::{
    self as core_tca, CatalogScreeningOptions, CatalogScreeningResult, CatalogStateVector,
    TcaCatalogEntry, TcaPropagatedCovarianceOptions, TcaSatelliteWithCovariance,
};

unsafe fn satellites_from_c(
    fn_name: &str,
    arg_name: &str,
    satellites: *const *const SidereonSgp4Satellite,
    count: usize,
) -> Result<Vec<Satellite>, SidereonStatus> {
    require_slice(satellites, count, fn_name, arg_name)?
        .iter()
        .enumerate()
        .map(|(index, satellite)| {
            require_ref(*satellite, fn_name, &format!("{arg_name}[{index}]"))
                .map(|satellite| satellite.inner.clone())
        })
        .collect()
}

/// Find the closest approaches of two satellites in a window, as
/// sidereon_find_tca_candidates_from_tles. Variable-length output contract.
///
/// Safety: primary and secondary are live handles; options points to its structure; out
/// points to len entries or is NULL when len is 0; out_written and out_required point to
/// size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_find_tca_candidates(
    primary: *const SidereonSgp4Satellite,
    secondary: *const SidereonSgp4Satellite,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    options: *const SidereonTcaFinderOptions,
    out: *mut SidereonTcaCandidate,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_find_tca_candidates";
    clear_outputs!([out_written, out_required; out => len], [primary, secondary, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let primary = c_try!(require_ref(primary, OP, "primary"));
        let secondary = c_try!(require_ref(secondary, OP, "secondary"));
        let options = c_try!(require_ref(options, OP, "options"));
        let candidates = c_try!(core_tca::find_tca_candidates(
            &primary.inner,
            &secondary.inner,
            TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
            TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
            tca_finder_options_from_c(options),
        )
        .map_err(|error| map_tca_error(OP, error)));
        let rows: Vec<_> = candidates
            .iter()
            .map(SidereonTcaCandidate::from_core)
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Find the closest approaches of two satellites with their collision probabilities, as
/// sidereon_find_tca_conjunctions_from_tles_v2. Variable-length output contract.
///
/// Safety: primary and secondary are live handles; tca_options and pc_options point to
/// their structures; out points to len entries or is NULL when len is 0; out_written and
/// out_required point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_find_tca_conjunctions(
    primary: *const SidereonSgp4Satellite,
    secondary: *const SidereonSgp4Satellite,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPcOptionsV2,
    out: *mut SidereonTcaConjunction,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_find_tca_conjunctions";
    clear_outputs!(
        [out_written, out_required; out => len],
        [primary, secondary, tca_options, pc_options]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let primary = c_try!(require_ref(primary, OP, "primary"));
        let secondary = c_try!(require_ref(secondary, OP, "secondary"));
        let tca_options = c_try!(require_ref(tca_options, OP, "tca_options"));
        let pc_options = c_try!(require_ref(pc_options, OP, "pc_options"));
        let conjunctions = c_try!(core_tca::find_tca_conjunctions(
            &primary.inner,
            &secondary.inner,
            TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
            TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
            tca_finder_options_from_c(tca_options),
            c_try!(tca_pc_options_v2_from_c(OP, pc_options)),
        )
        .map_err(|error| map_tca_error(OP, error)));
        let rows: Vec<_> = conjunctions
            .iter()
            .map(SidereonTcaConjunction::from_core)
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Find the closest approaches of two satellites with collision probabilities from state
/// covariances that are propagated from the epochs of the elements, as
/// sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2.
/// Variable-length output contract.
///
/// Safety: primary and secondary are live handles; tca_options and pc_options point to
/// their structures; force_options is NULL or points to its structure; out points to len
/// entries or is NULL when len is 0; out_written and out_required point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_find_tca_conjunctions_with_propagated_covariance(
    primary: *const SidereonSgp4Satellite,
    secondary: *const SidereonSgp4Satellite,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPropagatedCovariancePcOptionsV2,
    force_options: *const SidereonTcaForceOptions,
    out: *mut SidereonTcaConjunction,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_find_tca_conjunctions_with_propagated_covariance";
    clear_outputs!(
        [out_written, out_required; out => len],
        [primary, secondary, tca_options, pc_options, force_options]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let primary = c_try!(require_ref(primary, OP, "primary"));
        let secondary = c_try!(require_ref(secondary, OP, "secondary"));
        let tca_options = c_try!(require_ref(tca_options, OP, "tca_options"));
        let options = c_try!(propagated_covariance_options_v2_from_c(
            OP,
            pc_options,
            force_options
        ));
        let conjunctions = c_try!(core_tca::find_tca_conjunctions_with_propagated_covariance(
            &primary.inner,
            &secondary.inner,
            TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
            TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
            tca_finder_options_from_c(tca_options),
            options,
        )
        .map_err(|error| map_tca_error(OP, error)));
        let rows: Vec<_> = conjunctions
            .iter()
            .map(SidereonTcaConjunction::from_core)
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// The collision probability of a closest approach that is already known, from state
/// covariances that are propagated from the epochs of the elements.
///
/// Safety: primary and secondary are live handles; candidate and pc_options point to
/// their structures; force_options is NULL or points to its structure; out points to a
/// SidereonTcaConjunction.
#[no_mangle]
pub unsafe extern "C" fn sidereon_tca_collision_probability_with_propagated_covariance(
    primary: *const SidereonSgp4Satellite,
    secondary: *const SidereonSgp4Satellite,
    candidate: *const SidereonTcaCandidate,
    pc_options: *const SidereonTcaPropagatedCovariancePcOptionsV2,
    force_options: *const SidereonTcaForceOptions,
    out: *mut SidereonTcaConjunction,
) -> SidereonStatus {
    const OP: &str = "sidereon_tca_collision_probability_with_propagated_covariance";
    clear_outputs!(
        [out],
        [primary, secondary, candidate, pc_options, force_options]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let primary = c_try!(require_ref(primary, OP, "primary"));
        let secondary = c_try!(require_ref(secondary, OP, "secondary"));
        let candidate = c_try!(require_ref(candidate, OP, "candidate"));
        let options = c_try!(propagated_covariance_options_v2_from_c(
            OP,
            pc_options,
            force_options
        ));
        let conjunction = c_try!(
            core_tca::tca_collision_probability_with_propagated_covariance(
                &primary.inner,
                &secondary.inner,
                candidate.to_core(),
                options,
            )
            .map_err(|error| map_tca_error(OP, error))
        );
        *out = SidereonTcaConjunction::from_core(&conjunction);
        SidereonStatus::Ok
    })
}

/// Screen a satellite against a list for approaches within a distance, as
/// sidereon_screen_tca_candidates_from_tle_catalog. `parallel` uses several threads; the
/// result is the same. Variable-length output contract.
///
/// Safety: primary is a live handle; secondaries points to secondary_count live handles;
/// options points to its structure; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_screen_tca_candidates(
    primary: *const SidereonSgp4Satellite,
    secondaries: *const *const SidereonSgp4Satellite,
    secondary_count: usize,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    miss_distance_threshold_km: f64,
    options: *const SidereonTcaFinderOptions,
    parallel: bool,
    out: *mut SidereonTcaScreeningHit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_screen_tca_candidates";
    clear_outputs!(
        [out_written, out_required; out => len],
        [primary, secondaries => secondary_count, options],
        [crate::pointee_ranges(secondaries, secondary_count)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let primary = c_try!(require_ref(primary, OP, "primary"));
        let secondaries = c_try!(satellites_from_c(
            OP,
            "secondaries",
            secondaries,
            secondary_count
        ));
        let options = c_try!(require_ref(options, OP, "options"));
        let screen = if parallel {
            core_tca::screen_tca_candidates_parallel
        } else {
            core_tca::screen_tca_candidates_serial
        };
        let hits = c_try!(screen(
            &primary.inner,
            &secondaries,
            TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
            TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
            miss_distance_threshold_km,
            tca_finder_options_from_c(options),
        )
        .map_err(|error| map_tca_error(OP, error)));
        let rows: Vec<_> = hits
            .iter()
            .map(|hit| SidereonTcaScreeningHit {
                secondary_index: hit.secondary_index,
                candidate: SidereonTcaCandidate::from_core(&hit.candidate),
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

fn conjunction_hits(
    hits: &[core_tca::TcaScreeningConjunctionHit],
) -> Vec<SidereonTcaScreeningConjunctionHit> {
    hits.iter()
        .map(|hit| SidereonTcaScreeningConjunctionHit {
            secondary_index: hit.secondary_index,
            conjunction: SidereonTcaConjunction::from_core(&hit.conjunction),
        })
        .collect()
}

/// Screen a satellite against a list and compute the collision probability of each
/// approach within a distance, as sidereon_screen_tca_conjunctions_from_tle_catalog_v2.
/// `parallel` uses several threads; the result is the same. Variable-length output
/// contract.
///
/// Safety: primary is a live handle; secondaries points to secondary_count live handles;
/// tca_options and pc_options point to their structures; out points to len entries or is
/// NULL when len is 0; out_written and out_required point to size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_screen_tca_conjunctions(
    primary: *const SidereonSgp4Satellite,
    secondaries: *const *const SidereonSgp4Satellite,
    secondary_count: usize,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    miss_distance_threshold_km: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPcOptionsV2,
    parallel: bool,
    out: *mut SidereonTcaScreeningConjunctionHit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_screen_tca_conjunctions";
    clear_outputs!(
        [out_written, out_required; out => len],
        [primary, secondaries => secondary_count, tca_options, pc_options],
        [crate::pointee_ranges(secondaries, secondary_count)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let primary = c_try!(require_ref(primary, OP, "primary"));
        let secondaries = c_try!(satellites_from_c(
            OP,
            "secondaries",
            secondaries,
            secondary_count
        ));
        let tca_options = c_try!(require_ref(tca_options, OP, "tca_options"));
        let pc_options = c_try!(require_ref(pc_options, OP, "pc_options"));
        let screen = if parallel {
            core_tca::screen_tca_conjunctions_parallel
        } else {
            core_tca::screen_tca_conjunctions_serial
        };
        let hits = c_try!(screen(
            &primary.inner,
            &secondaries,
            TcaJulianDate(window_start_jd_whole, window_start_jd_fraction),
            TcaJulianDate(window_end_jd_whole, window_end_jd_fraction),
            miss_distance_threshold_km,
            tca_finder_options_from_c(tca_options),
            c_try!(tca_pc_options_v2_from_c(OP, pc_options)),
        )
        .map_err(|error| map_tca_error(OP, error)));
        write_list(
            OP,
            &conjunction_hits(&hits),
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// A satellite with the covariance of its state at the epoch of its elements.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaSatelliteWithCovariance {
    /// The satellite, which stays with the caller.
    pub satellite: *const SidereonSgp4Satellite,
    /// Covariance of the TEME state, km², km²/s and km²/s², by rows.
    pub covariance0: [[f64; 6]; 6],
}

/// Screen a satellite against a list and compute the collision probability of each
/// approach within a distance, from state covariances that are propagated from the epochs
/// of the elements. Each satellite states its own covariance: the two covariances of
/// `pc_options` have to be zero, as its init function leaves them. `force_options` may be
/// NULL. `parallel` uses several threads; the result is the same. Variable-length output
/// contract.
///
/// Safety: primary points to its structure and secondaries to secondary_count of them,
/// each with a live handle; tca_options and pc_options point to their structures; out
/// points to len entries or is NULL when len is 0; out_written and out_required point to
/// size_t.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_screen_tca_conjunctions_with_propagated_covariance(
    primary: *const SidereonTcaSatelliteWithCovariance,
    secondaries: *const SidereonTcaSatelliteWithCovariance,
    secondary_count: usize,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    miss_distance_threshold_km: f64,
    tca_options: *const SidereonTcaFinderOptions,
    pc_options: *const SidereonTcaPropagatedCovariancePcOptionsV2,
    force_options: *const SidereonTcaForceOptions,
    parallel: bool,
    out: *mut SidereonTcaScreeningConjunctionHit,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_screen_tca_conjunctions_with_propagated_covariance";
    clear_outputs!(
        [out_written, out_required; out => len],
        [primary, secondaries => secondary_count, tca_options, pc_options, force_options]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let with_covariance = |name: &str, row: &SidereonTcaSatelliteWithCovariance| {
            let satellite = require_ref(row.satellite, OP, &format!("{name}.satellite"))?;
            let covariance = Covariance6::try_from_matrix(row.covariance0)
                .map_err(|error| extra_invalid_arg(OP, format!("{name}.covariance0: {error:?}")))?;
            Ok::<_, SidereonStatus>(TcaSatelliteWithCovariance::new(
                &satellite.inner,
                covariance,
            ))
        };
        let primary = c_try!(with_covariance(
            "primary",
            c_try!(require_ref(primary, OP, "primary"))
        ));
        let rows = c_try!(require_slice(
            secondaries,
            secondary_count,
            OP,
            "secondaries"
        ));
        let mut secondaries = Vec::with_capacity(rows.len());
        for (index, row) in rows.iter().enumerate() {
            secondaries.push(c_try!(with_covariance(
                &format!("secondaries[{index}]"),
                row
            )));
        }
        let tca_options = c_try!(require_ref(tca_options, OP, "tca_options"));
        let base = &c_try!(require_ref(pc_options, OP, "pc_options")).base;
        if base.primary_covariance0 != [[0.0; 6]; 6] || base.secondary_covariance0 != [[0.0; 6]; 6]
        {
            return extra_invalid_arg(
                OP,
                "the covariances of pc_options are not read: state them with the satellites",
            );
        }
        let pc = c_try!(propagated_covariance_options_v2_from_c(
            OP,
            pc_options,
            force_options
        ));
        let mut options = TcaPropagatedCovarianceOptions::new(pc.hard_body_radius_km, pc.method);
        options.force_model = pc.force_model;
        options.integrator = pc.integrator;
        options.integrator_options = pc.integrator_options;
        options.process_noise = pc.process_noise;
        let screen = if parallel {
            core_tca::screen_tca_conjunctions_with_propagated_covariance_parallel
        } else {
            core_tca::screen_tca_conjunctions_with_propagated_covariance_serial
        };
        let hits = c_try!(screen(
            primary,
            &secondaries,
            tca_window(
                window_start_jd_whole,
                window_start_jd_fraction,
                window_end_jd_whole,
                window_end_jd_fraction,
            ),
            miss_distance_threshold_km,
            tca_finder_options_from_c(tca_options),
            options,
        )
        .map_err(|error| map_tca_error(OP, error)));
        write_list(
            OP,
            &conjunction_hits(&hits),
            out,
            len,
            out_written,
            out_required,
        )
    })
}

/// A named satellite of a catalog for sidereon_screen_tca_satellite_catalog.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonTcaCatalogSatellite {
    /// Null-terminated name of at most 1024 bytes.
    pub name: *const c_char,
    /// The satellite, which stays with the caller.
    pub satellite: *const SidereonSgp4Satellite,
}

/// Screen every pair of a list of satellites, as sidereon_screen_tca_catalog. A satellite
/// that SGP4 cannot propagate in the window is listed in the errors of the report. NULL
/// options take the defaults. Release the report with sidereon_tca_catalog_report_free.
///
/// Safety: catalog points to count entries, each with a text and a live handle; options
/// is NULL or points to its structure; out points to handle storage.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_screen_tca_satellite_catalog(
    catalog: *const SidereonTcaCatalogSatellite,
    count: usize,
    window_start_jd_whole: f64,
    window_start_jd_fraction: f64,
    window_end_jd_whole: f64,
    window_end_jd_fraction: f64,
    miss_distance_threshold_km: f64,
    options: *const SidereonTcaCatalogScreeningOptionsV1,
    out: *mut *mut SidereonTcaCatalogScreeningReport,
) -> SidereonStatus {
    const OP: &str = "sidereon_screen_tca_satellite_catalog";
    clear_outputs!([out], [catalog => count, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let catalog = c_try!(require_slice(catalog, count, OP, "catalog"));
        let mut entries = Vec::with_capacity(catalog.len());
        for (index, row) in catalog.iter().enumerate() {
            let name = c_try!(parse_bounded_c_string(
                OP,
                &format!("catalog[{index}].name"),
                row.name,
                1024
            ));
            let satellite = c_try!(require_ref(
                row.satellite,
                OP,
                &format!("catalog[{index}].satellite")
            ));
            entries.push(
                TcaCatalogEntry::new(name, satellite.inner.elements().clone())
                    .with_opsmode(satellite.inner.opsmode()),
            );
        }
        let report = c_try!(screen_catalog_entries(
            OP,
            &entries,
            (0..entries.len()).collect(),
            Vec::new(),
            tca_window(
                window_start_jd_whole,
                window_start_jd_fraction,
                window_end_jd_whole,
                window_end_jd_fraction,
            ),
            miss_distance_threshold_km,
            options,
        ));
        write_boxed_handle(out, report);
        SidereonStatus::Ok
    })
}

/// An object of a state vector catalog, all in one inertial frame at one instant.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCatalogStateVector {
    /// Position, km.
    pub position_km: [f64; 3],
    /// Velocity, km/s.
    pub velocity_km_s: [f64; 3],
    /// Position covariance, km².
    pub covariance_km2: [[f64; 3]; 3],
    /// Radius of the object, km. The radii of a pair are added.
    pub hard_body_radius_km: f64,
}

/// Options for sidereon_screen_state_vector_catalog.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonCatalogScreeningOptions {
    /// Largest distance of a pair, km.
    pub miss_threshold_km: f64,
    /// Least collision probability of a row. A pair whose probability cannot be computed
    /// stays in the result.
    pub pc_threshold: f64,
    /// SidereonPcMethod code.
    pub method: u32,
}

/// Fill the options with the defaults of the engine.
///
/// Safety: out points to a SidereonCatalogScreeningOptions.
#[no_mangle]
pub unsafe extern "C" fn sidereon_catalog_screening_options_init(
    out: *mut SidereonCatalogScreeningOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_catalog_screening_options_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let defaults = CatalogScreeningOptions::default();
        *out = SidereonCatalogScreeningOptions {
            miss_threshold_km: defaults.miss_threshold_km,
            pc_threshold: defaults.pc_threshold,
            method: pc_method_to_c(defaults.method) as u32,
        };
        SidereonStatus::Ok
    })
}

/// A pair of a state vector catalog.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonCatalogPair {
    /// Index of the first object.
    pub first_index: usize,
    /// Index of the second object, larger than the first.
    pub second_index: usize,
    /// Distance, km.
    pub miss_km: f64,
}

/// List the pairs of positions that are at most a distance apart, ordered by their
/// indices. A number that is not finite is refused. Variable-length output contract.
///
/// Safety: positions_km points to count positions; out points to len entries or is NULL
/// when len is 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_screen_catalog_pairs(
    positions_km: *const SidereonVector3,
    count: usize,
    miss_threshold_km: f64,
    out: *mut SidereonCatalogPair,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_screen_catalog_pairs";
    clear_outputs!([out_written, out_required; out => len], [positions_km => count]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let positions: Vec<[f64; 3]> =
            c_try!(require_slice(positions_km, count, OP, "positions_km"))
                .iter()
                .map(|position| position.xyz)
                .collect();
        c_try!(finite_distances(OP, &positions, miss_threshold_km));
        let pairs: Vec<_> = core_tca::screen_catalog_pairs(&positions, miss_threshold_km)
            .into_iter()
            .map(|(first_index, second_index, miss_km)| SidereonCatalogPair {
                first_index,
                second_index,
                miss_km,
            })
            .collect();
        write_list(OP, &pairs, out, len, out_written, out_required)
    })
}

/// A distance to a position that is not a number is above no threshold and below none, so
/// the pair would be left out without a word.
fn finite_distances(
    fn_name: &str,
    positions: &[[f64; 3]],
    miss_threshold_km: f64,
) -> Result<(), SidereonStatus> {
    if !miss_threshold_km.is_finite() || miss_threshold_km < 0.0 {
        return Err(extra_invalid_arg(
            fn_name,
            "miss_threshold_km must be finite and not negative",
        ));
    }
    match positions
        .iter()
        .position(|position| !position.iter().all(|value| value.is_finite()))
    {
        Some(index) => Err(extra_invalid_arg(
            fn_name,
            format!("the position of object {index} must be finite"),
        )),
        None => Ok(()),
    }
}

/// A row of sidereon_screen_state_vector_catalog.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonCatalogScreeningRow {
    /// The two objects and their distance.
    pub pair: SidereonCatalogPair,
    /// Whether the collision probability is there. Without it
    /// sidereon_catalog_screening_error_payload has the reason.
    pub has_probability: bool,
    /// Collision probability and its parts; zeros without one.
    pub probability: SidereonCollisionPc,
}

/// Rows of a screening of state vectors. Opaque to C. Release with
/// sidereon_catalog_screening_free.
pub struct SidereonCatalogScreening {
    rows: Vec<CatalogScreeningResult>,
}

/// Screen the pairs of a catalog of state vectors: those within `miss_threshold_km` with a
/// collision probability of at least `pc_threshold`, the largest probability first. NULL
/// options take the defaults. A number that is not finite in a position is refused. Give
/// the handle back with sidereon_catalog_screening_free.
///
/// Safety: objects points to count entries; options is NULL or points to its structure;
/// out points to handle storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_screen_state_vector_catalog(
    objects: *const SidereonCatalogStateVector,
    count: usize,
    options: *const SidereonCatalogScreeningOptions,
    out: *mut *mut SidereonCatalogScreening,
) -> SidereonStatus {
    const OP: &str = "sidereon_screen_state_vector_catalog";
    clear_outputs!([out], [objects => count, options]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let objects: Vec<_> = c_try!(require_slice(objects, count, OP, "objects"))
            .iter()
            .map(|object| CatalogStateVector {
                id: None,
                position_km: object.position_km,
                velocity_km_s: object.velocity_km_s,
                covariance_km2: object.covariance_km2,
                hard_body_radius_km: object.hard_body_radius_km,
            })
            .collect();
        let mut core = CatalogScreeningOptions::default();
        if let Some(options) = options.as_ref() {
            core.miss_threshold_km = options.miss_threshold_km;
            core.pc_threshold = options.pc_threshold;
            core.method = c_try!(pc_method_from_c(OP, options.method));
        }
        let positions: Vec<_> = objects.iter().map(|object| object.position_km).collect();
        c_try!(finite_distances(OP, &positions, core.miss_threshold_km));
        if !(0.0..=1.0).contains(&core.pc_threshold) {
            return extra_invalid_arg(OP, "pc_threshold must be from 0 to 1");
        }
        let rows = core_tca::screen_state_vector_catalog(&objects, core);
        write_boxed_handle(out, SidereonCatalogScreening { rows });
        SidereonStatus::Ok
    })
}

/// Copy the rows of a screening. Variable-length output contract.
///
/// Safety: screening is a live handle; out points to len entries or is NULL when len is
/// 0; out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_catalog_screening_rows(
    screening: *const SidereonCatalogScreening,
    out: *mut SidereonCatalogScreeningRow,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_catalog_screening_rows";
    clear_outputs!([out_written, out_required; out => len], [screening]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let screening = c_try!(require_ref(screening, OP, "screening"));
        let rows: Vec<_> = screening
            .rows
            .iter()
            .map(|row| {
                let pc = row
                    .collision
                    .as_ref()
                    .map(|collision| &collision.probability);
                let number = |value: Option<f64>| value.unwrap_or(0.0);
                SidereonCatalogScreeningRow {
                    pair: SidereonCatalogPair {
                        first_index: row.candidate.i,
                        second_index: row.candidate.j,
                        miss_km: row.candidate.miss_km,
                    },
                    has_probability: pc.is_some(),
                    probability: SidereonCollisionPc {
                        pc: number(pc.map(|pc| pc.pc)),
                        miss_km: number(pc.map(|pc| pc.miss_km)),
                        relative_speed_km_s: number(pc.map(|pc| pc.relative_speed_km_s)),
                        sigma_x_km: number(pc.map(|pc| pc.sigma_x_km)),
                        sigma_z_km: number(pc.map(|pc| pc.sigma_z_km)),
                    },
                }
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Copy the reason why a row has no collision probability as JSON, UTF-8 without a
/// terminator. A row with one is refused. Variable-length output contract.
///
/// Safety: screening is a live handle; out points to len bytes or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_catalog_screening_error_payload(
    screening: *const SidereonCatalogScreening,
    row_index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_catalog_screening_error_payload";
    clear_outputs!([out_written, out_required; out => len], [screening]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let screening = c_try!(require_ref(screening, OP, "screening"));
        let Some(row) = screening.rows.get(row_index) else {
            return extra_invalid_arg(OP, format!("row_index {row_index} out of range"));
        };
        let Some(error) = &row.error else {
            return extra_invalid_arg(OP, format!("row {row_index} has a probability"));
        };
        let text = conjunction_error_value(error).to_string();
        write_list(OP, text.as_bytes(), out, len, out_written, out_required)
    })
}

/// Release a screening. NULL is allowed.
///
/// Safety: screening is a handle of sidereon_screen_state_vector_catalog or NULL.
#[no_mangle]
pub unsafe extern "C" fn sidereon_catalog_screening_free(screening: *mut SidereonCatalogScreening) {
    ffi_boundary("sidereon_catalog_screening_free", (), || {
        free_boxed(screening)
    });
}
