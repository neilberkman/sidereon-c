//! Satellite states outside the records of a product: the setting of a source
//! that allows them, and which satellites of a solve had one.

use super::*;
use crate::ephemeris_source::{
    with_observable_ephemeris_source, ObservableSourceVisitor, SidereonEphemerisSourceRef,
};
use crate::precise::*;
use crate::precise_artifact::*;
use crate::spp::*;
use crate::velocity::*;

/// State whether predictions, transmit-time evaluations and batches with this
/// product may use satellite states up to 900 s outside the satellite's
/// records. Off when the product is loaded: those functions then return an
/// error for such an epoch. Receiver solves use such states with either
/// setting; sidereon_spp_solution_extrapolated_sat_ids names the satellites.
///
/// Safety: sp3 must be a live handle that no other call uses meanwhile.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_set_extrapolation(
    sp3: *mut SidereonSp3,
    extrapolate: bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_sp3_set_extrapolation";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let sp3 = c_try!(require_mut(sp3, FN, "sp3"));
        let options = sp3
            .inner
            .interpolation_options()
            .with_extrapolate(extrapolate);
        let product = sp3.inner.clone().with_interpolation_options(options);
        sp3.replace(product);
        SidereonStatus::Ok
    })
}

/// sidereon_sp3_set_extrapolation for a precise-ephemeris sample source.
///
/// Safety: samples must be a live handle that no other call uses meanwhile.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_ephemeris_samples_set_extrapolation(
    samples: *mut SidereonPreciseEphemerisSamples,
    extrapolate: bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_precise_ephemeris_samples_set_extrapolation";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let samples = c_try!(require_mut(samples, FN, "samples"));
        let options = samples
            .inner
            .interpolation_options()
            .with_extrapolate(extrapolate);
        samples.inner = samples.inner.clone().with_interpolation_options(options);
        SidereonStatus::Ok
    })
}

/// sidereon_sp3_set_extrapolation for a precise-ephemeris interpolant.
///
/// Safety: interpolant must be a live handle that no other call uses meanwhile.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_ephemeris_interpolant_set_extrapolation(
    interpolant: *mut SidereonPreciseEphemerisInterpolant,
    extrapolate: bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_precise_ephemeris_interpolant_set_extrapolation";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let interpolant = c_try!(require_mut(interpolant, FN, "interpolant"));
        let options = interpolant
            .inner
            .interpolation_options()
            .with_extrapolate(extrapolate);
        interpolant.inner = interpolant
            .inner
            .clone()
            .with_interpolation_options(options);
        SidereonStatus::Ok
    })
}

/// sidereon_sp3_set_extrapolation for an interpolant artifact. The setting is
/// that of the handle; the artifact does not hold it.
///
/// Safety: artifact must be a live handle that no other call uses meanwhile.
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_interpolant_artifact_set_extrapolation(
    artifact: *mut SidereonPreciseInterpolantArtifact,
    extrapolate: bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_precise_interpolant_artifact_set_extrapolation";
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let artifact = c_try!(require_mut(artifact, FN, "artifact"));
        // Setting the option moves the reader and cannot fail in between.
        let inner: *mut _ = &mut artifact.inner;
        inner.write(inner.read().with_extrapolate(extrapolate));
        SidereonStatus::Ok
    })
}

/// Write whether the state of a satellite at `t_j2000_s` lies outside its
/// records in the source, so that the source extrapolates it. False for a
/// broadcast source, whose records have a validity of their own.
///
/// A solve extrapolates the state of a satellite where this holds at the receive
/// time and at the transmission time, which is the receive time less the
/// pseudorange over the speed of light. The solutions of single-point and
/// velocity solves name these satellites; for static and precise-point solves
/// this function answers it.
///
/// Safety: source must point to an initialized SidereonEphemerisSourceRef with
/// live handles; sat_id must be a bounded null-terminated satellite token;
/// out_extrapolates must point to a bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_extrapolates_at_j2000_s(
    source: *const SidereonEphemerisSourceRef,
    sat_id: *const c_char,
    t_j2000_s: f64,
    out_extrapolates: *mut bool,
) -> SidereonStatus {
    const FN: &str = "sidereon_ephemeris_extrapolates_at_j2000_s";
    struct Visitor {
        satellite: GnssSatelliteId,
        t_j2000_s: f64,
    }
    impl ObservableSourceVisitor<bool> for Visitor {
        fn visit<S>(self, source: &S) -> bool
        where
            S: EphemerisSource + ObservableEphemerisSource,
        {
            ObservableEphemerisSource::extrapolates_at_j2000_s(
                source,
                self.satellite,
                self.t_j2000_s,
            )
        }
    }
    clear_outputs!(
        [out_extrapolates],
        [source],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    ffi_boundary(FN, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_extrapolates, FN, "out_extrapolates"));
        *out = false;
        let satellite = c_try!(parse_satellite_token(FN, sat_id));
        if !t_j2000_s.is_finite() {
            return extra_invalid_arg(FN, "t_j2000_s must be finite");
        }
        *out = c_try!(with_observable_ephemeris_source(
            FN,
            source,
            Visitor {
                satellite,
                t_j2000_s
            }
        ));
        SidereonStatus::Ok
    })
}

unsafe fn copy_satellites(
    fn_name: &str,
    satellites: &[GnssSatelliteId],
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> Result<(), SidereonStatus> {
    let tokens: Vec<SidereonSatelliteToken> =
        satellites.iter().copied().map(satellite_token).collect();
    copy_prefix_to_c(fn_name, "out", &tokens, out, len, out_written, out_required)
}

/// Copy the used satellites whose state lies outside their records in the
/// product. A solve accepts such states up to 900 s past the records, where the
/// orbit error can reach decimetres. Uses the variable-length output contract
/// documented at the top of the header.
///
/// Safety: sol must be a live solution handle; out must point to at least len
/// writable entries or be NULL when len is 0; out_written and out_required must
/// point to size_t values.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spp_solution_extrapolated_sat_ids(
    sol: *const SidereonSppSolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_spp_solution_extrapolated_sat_ids";
    clear_outputs!([out_written, out_required; out => len], [sol]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let sol = c_try!(require_ref(sol, FN, "solution"));
        c_try!(copy_satellites(
            FN,
            &sol.inner.extrapolated_sats,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

/// sidereon_spp_solution_extrapolated_sat_ids for a velocity solution.
///
/// Safety: as sidereon_spp_solution_extrapolated_sat_ids.
#[no_mangle]
pub unsafe extern "C" fn sidereon_velocity_solution_extrapolated_sat_ids(
    solution: *const SidereonVelocitySolution,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const FN: &str = "sidereon_velocity_solution_extrapolated_sat_ids";
    clear_outputs!([out_written, out_required; out => len], [solution]);
    ffi_boundary(FN, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(FN, out_written, out_required));
        let solution = c_try!(require_ref(solution, FN, "solution"));
        c_try!(copy_satellites(
            FN,
            &solution.inner.extrapolated_sats,
            out,
            len,
            out_written,
            out_required
        ));
        SidereonStatus::Ok
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ephemeris_source::sidereon_ephemeris_source_ref_sp3;

    #[test]
    fn a_source_serves_epochs_past_its_records_only_where_stated() {
        let text =
            include_bytes!("../tests/fixtures/sp3/GBM0MGXRAP_20201770000_01D_05M_ORB_120epoch.sp3");
        unsafe {
            let mut sp3 = ptr::null_mut();
            assert_eq!(
                crate::sp3::sidereon_sp3_load(text.as_ptr(), text.len(), &mut sp3),
                SidereonStatus::Ok
            );
            let satellite = GnssSatelliteId::new(GnssSystem::Gps, 1).expect("G01");
            let last = *(&*sp3).inner.epochs_j2000_seconds().last().expect("epochs");
            let predict = |source: &dyn ObservableEphemerisSource, t: f64| {
                observables_predict(
                    source,
                    satellite,
                    [6_378_137.0, 0.0, 0.0],
                    t,
                    PredictOptions::default(),
                )
                .is_ok()
            };
            assert!(predict(&(*sp3).inner, last));
            assert!(!predict(&(*sp3).inner, last + 300.0));
            assert_eq!(
                sidereon_sp3_set_extrapolation(sp3, true),
                SidereonStatus::Ok
            );
            assert!(predict(&(*sp3).inner, last + 300.0));

            let mut source = std::mem::MaybeUninit::uninit();
            assert_eq!(
                sidereon_ephemeris_source_ref_sp3(sp3, source.as_mut_ptr()),
                SidereonStatus::Ok
            );
            for (t, expected) in [(last, false), (last + 300.0, true)] {
                let mut extrapolates = !expected;
                assert_eq!(
                    sidereon_ephemeris_extrapolates_at_j2000_s(
                        source.as_ptr(),
                        c"G01".as_ptr(),
                        t,
                        &mut extrapolates
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(extrapolates, expected);
            }

            let mut interpolant = ptr::null_mut();
            assert_eq!(
                sidereon_precise_ephemeris_interpolant_from_sp3(sp3, &mut interpolant),
                SidereonStatus::Ok
            );
            let mut samples = SidereonPreciseEphemerisSamples {
                inner: PreciseEphemerisSamples::from_samples(
                    (*sp3).inner.precise_ephemeris_samples(),
                )
                .expect("samples"),
                source_samples_v2: None,
                source_accuracy_v2: None,
            };
            for extrapolate in [false, true] {
                assert_eq!(
                    sidereon_precise_ephemeris_interpolant_set_extrapolation(
                        interpolant,
                        extrapolate
                    ),
                    SidereonStatus::Ok
                );
                assert_eq!(
                    sidereon_precise_ephemeris_samples_set_extrapolation(&mut samples, extrapolate),
                    SidereonStatus::Ok
                );
                assert_eq!(predict(&(*interpolant).inner, last + 300.0), extrapolate);
                assert_eq!(predict(&samples.inner, last + 300.0), extrapolate);
            }
            sidereon_precise_ephemeris_interpolant_free(interpolant);
            crate::sp3::sidereon_sp3_free(sp3);
            assert_eq!(
                sidereon_sp3_set_extrapolation(ptr::null_mut(), true),
                SidereonStatus::NullPointer
            );
        }
    }
}
