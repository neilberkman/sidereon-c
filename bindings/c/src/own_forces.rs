//! Difference quotients of an acceleration of the caller, a gravity field from own
//! coefficients, and the coefficient corrections of the solid Earth tides and the pole tide.

use super::*;
use crate::covariance::map_propagation_error;
use crate::engine_error::engine_error_operation_boundary;
use crate::force_models::{
    force_context_from_c, write_guarded_force_model, SidereonAccelerationPartials,
    SidereonForceModel,
};
use crate::gravity_field::{
    SidereonSphericalHarmonicCoefficient, SidereonSphericalHarmonicGravity,
};
use sidereon_core::astro::error::PropagationError;
use sidereon_core::astro::forces::{
    difference_quotient_partials, ForceModel, SolidEarthPoleTideGravity, SolidEarthTideGravity,
    SphericalHarmonicCoefficient, SphericalHarmonicGravity,
};
use sidereon_core::astro::propagator::PropagationContext;
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::Arc;

/// Number of coefficients that the solid Earth tides correct: degrees 2 and 3 in full and
/// orders 0 to 2 of degree 4.
pub const SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT: usize = 10;

/// Function of the caller that gives an acceleration.
///
/// `state` has the epoch in TDB seconds since J2000, the position in kilometres and the
/// velocity in kilometres per second. `parameters` are the parameter_count values given to
/// the call, NULL when there are none. Write the acceleration, km/s^2, to the three doubles
/// at `out_acceleration_km_s2`, which are NaN when the function is called, and return 0.
/// Any other return value ends the call with `SIDEREON_STATUS_INVALID_ARGUMENT`; it is in
/// the message. The function is called on the thread of the caller and must not throw a
/// C++ exception.
pub type SidereonAccelerationFunction = Option<
    unsafe extern "C" fn(
        user_data: *mut c_void,
        state: *const SidereonCartesianState,
        parameters: *const f64,
        parameter_count: usize,
        out_acceleration_km_s2: *mut f64,
    ) -> i32,
>;

/// An acceleration of the caller. It lives for one call of the interface, on its thread.
struct OwnAcceleration {
    function: unsafe extern "C" fn(
        *mut c_void,
        *const SidereonCartesianState,
        *const f64,
        usize,
        *mut f64,
    ) -> i32,
    user_data: *mut c_void,
    parameter_count: usize,
    returned: AtomicI32,
}

// The engine evaluates difference quotients one after another on the calling thread.
unsafe impl Send for OwnAcceleration {}
unsafe impl Sync for OwnAcceleration {}

impl ForceModel for OwnAcceleration {
    fn parameter_count(&self) -> usize {
        self.parameter_count
    }

    fn acceleration(
        &self,
        state: &CartesianState,
        ctx: &PropagationContext,
    ) -> Result<nalgebra::Vector3<f64>, PropagationError> {
        self.acceleration_with_parameters(&[], state, ctx)
    }

    fn acceleration_with_parameters(
        &self,
        parameters: &[f64],
        state: &CartesianState,
        _ctx: &PropagationContext,
    ) -> Result<nalgebra::Vector3<f64>, PropagationError> {
        let state = cartesian_state_to_c(state);
        let mut found = [f64::NAN; 3];
        let stated = if parameters.is_empty() {
            ptr::null()
        } else {
            parameters.as_ptr()
        };
        let code = unsafe {
            (self.function)(
                self.user_data,
                &state,
                stated,
                parameters.len(),
                found.as_mut_ptr(),
            )
        };
        if code != 0 {
            self.returned.store(code, Ordering::Relaxed);
            return Err(PropagationError::InvalidInput(format!(
                "function returned {code}"
            )));
        }
        if found.iter().all(|value| value.is_finite()) {
            Ok(found.into())
        } else {
            Err(PropagationError::NumericalFailure(
                "acceleration not finite".into(),
            ))
        }
    }
}

/// Partial derivatives of an acceleration of the caller by central difference quotients:
/// a step of one millionth of the position or velocity, at least 1 mm and 1 um/s. The
/// function is called twelve times, and once more for a position of zero.
///
/// Safety: function is not NULL and follows SidereonAccelerationFunction; state points to a
/// SidereonCartesianState; parameters points to parameter_count doubles or is NULL when
/// there are none; out points to a SidereonAccelerationPartials.
#[no_mangle]
pub unsafe extern "C" fn sidereon_acceleration_difference_quotient_partials(
    function: SidereonAccelerationFunction,
    user_data: *mut c_void,
    state: *const SidereonCartesianState,
    parameters: *const f64,
    parameter_count: usize,
    out: *mut SidereonAccelerationPartials,
) -> SidereonStatus {
    const OP: &str = "sidereon_acceleration_difference_quotient_partials";
    clear_outputs!([out], [state, parameters => parameter_count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let Some(function) = function else {
            set_last_error(format!("{OP}: null function"));
            return SidereonStatus::NullPointer;
        };
        let state = cartesian_state_from_c(c_try!(require_ref(state, OP, "state")));
        let parameters = c_try!(require_slice(parameters, parameter_count, OP, "parameters"));
        let model = OwnAcceleration {
            function,
            user_data,
            parameter_count,
            returned: AtomicI32::new(0),
        };
        let found = difference_quotient_partials(
            &model,
            parameters,
            &state,
            &PropagationContext::default(),
        );
        match (model.returned.load(Ordering::Relaxed), found) {
            (0, Ok(partials)) => {
                *out = partials.into();
                SidereonStatus::Ok
            }
            (0, Err(error)) => map_propagation_error(OP, error),
            (code, _) => extra_invalid_arg(OP, format!("function returned {code}")),
        }
    })
}

/// Partial derivatives of the acceleration of a force model by the difference quotients of
/// sidereon_acceleration_difference_quotient_partials, such as to check those of
/// sidereon_force_model_acceleration_partials. context may be NULL.
///
/// Safety: model is live; state points to a SidereonCartesianState; parameters points to
/// parameter_count doubles or is NULL when there are none; context is NULL or readable
/// with live handles; out points to a SidereonAccelerationPartials apart from the inputs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_force_model_difference_quotient_partials(
    model: *const SidereonForceModel,
    state: *const SidereonCartesianState,
    parameters: *const f64,
    parameter_count: usize,
    context: *const SidereonPropagationContext,
    out: *mut SidereonAccelerationPartials,
) -> SidereonStatus {
    const OP: &str = "sidereon_force_model_difference_quotient_partials";
    clear_outputs!(
        [out],
        [model, state, parameters => parameter_count, context],
        [crate::context_ranges(context)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let model = c_try!(require_ref(model, OP, "model"));
        let state = cartesian_state_from_c(c_try!(require_ref(state, OP, "state")));
        let parameters = c_try!(require_slice(parameters, parameter_count, OP, "parameters"));
        let context = force_context_from_c(context, PropagationContext::default());
        *out = c_try!(
            difference_quotient_partials(&*model.inner, parameters, &state, &context)
                .map_err(|error| map_propagation_error(OP, error))
        )
        .into();
        SidereonStatus::Ok
    })
}

/// Create a gravity field from fully normalized coefficients.
///
/// Coefficients above max_degree or max_order, or below degree 2, are left out; one that
/// is absent is zero, and one that is there twice is refused. tide_system is a
/// SidereonGravityTideSystem.
///
/// Safety: coefficients points to count rows; out is writable handle storage. Release the
/// handle with sidereon_spherical_harmonic_gravity_free.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_spherical_harmonic_gravity_from_coefficients(
    mu_km3_s2: f64,
    reference_radius_km: f64,
    max_degree: u16,
    max_order: u16,
    coefficients: *const SidereonSphericalHarmonicCoefficient,
    count: usize,
    tide_system: u32,
    out: *mut *mut SidereonSphericalHarmonicGravity,
) -> SidereonStatus {
    const OP: &str = "sidereon_spherical_harmonic_gravity_from_coefficients";
    clear_outputs!([out], [coefficients => count]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let coefficients: Vec<_> = c_try!(require_slice(coefficients, count, OP, "coefficients"))
            .iter()
            .map(|row| SphericalHarmonicCoefficient {
                degree: row.degree,
                order: row.order,
                c: row.c,
                s: row.s,
            })
            .collect();
        let tide_system = c_try!(gravity_tide_system_from_c(OP, tide_system));
        let field = c_try!(SphericalHarmonicGravity::from_normalized_coefficients(
            mu_km3_s2,
            reference_radius_km,
            max_degree,
            max_order,
            &coefficients,
            tide_system,
        )
        .map_err(|error| map_propagation_error(OP, error)));
        write_boxed_handle(
            out,
            SidereonSphericalHarmonicGravity {
                inner: Arc::new(field),
            },
        );
        SidereonStatus::Ok
    })
}

/// Constants of a spherical harmonic field.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonSphericalHarmonicGravityInfo {
    /// Gravitational parameter, km^3/s^2.
    pub mu_km3_s2: f64,
    /// Reference radius, km.
    pub reference_radius_km: f64,
    /// Highest degree in use.
    pub max_degree: u16,
    /// Highest order in use.
    pub max_order: u16,
    /// Tide system of the coefficients, a SidereonGravityTideSystem.
    pub tide_system: u32,
}

/// Get the constants of a gravity field.
///
/// Safety: gravity is live; out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spherical_harmonic_gravity_info(
    gravity: *const SidereonSphericalHarmonicGravity,
    out: *mut SidereonSphericalHarmonicGravityInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_spherical_harmonic_gravity_info";
    clear_outputs!([out], [gravity]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let field = &c_try!(require_ref(gravity, OP, "gravity")).inner;
        *out = SidereonSphericalHarmonicGravityInfo {
            mu_km3_s2: field.mu_km3_s2(),
            reference_radius_km: field.reference_radius_km(),
            max_degree: field.max_degree(),
            max_order: field.max_order(),
            tide_system: tide_system_code(field.tide_system()),
        };
        SidereonStatus::Ok
    })
}

fn tide_system_code(system: CoreTideSystem) -> u32 {
    (match system {
        CoreTideSystem::TideFree => crate::ephemeris::SidereonGravityTideSystem::TideFree,
        CoreTideSystem::ZeroTide => crate::ephemeris::SidereonGravityTideSystem::ZeroTide,
        CoreTideSystem::MeanTide => crate::ephemeris::SidereonGravityTideSystem::MeanTide,
    }) as u32
}

/// Constants of the solid Earth tides. Fill it with sidereon_solid_earth_tide_options_init
/// or sidereon_solid_earth_tide_options_for_geopotential: the constants have to be above 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonSolidEarthTideOptions {
    /// Gravitational parameter of the Earth, km^3/s^2.
    pub mu_earth_km3_s2: f64,
    /// Reference radius of the corrected field, km.
    pub reference_radius_km: f64,
    /// Gravitational parameter of the Sun, km^3/s^2.
    pub gm_sun_km3_s2: f64,
    /// Gravitational parameter of the Moon, km^3/s^2.
    pub gm_moon_km3_s2: f64,
    /// Whether the corrections by tidal frequency, step 2 of section 6.2 of the IERS
    /// Conventions 2010, are added at an epoch.
    pub frequency_dependent: bool,
    /// Tide system of the field that is corrected, a SidereonGravityTideSystem: a field
    /// that has the permanent tide gets it only once.
    pub tide_system: u32,
}

impl From<SolidEarthTideGravity> for SidereonSolidEarthTideOptions {
    fn from(tide: SolidEarthTideGravity) -> Self {
        Self {
            mu_earth_km3_s2: tide.mu_earth_km3_s2,
            reference_radius_km: tide.reference_radius_km,
            gm_sun_km3_s2: tide.gm_sun_km3_s2,
            gm_moon_km3_s2: tide.gm_moon_km3_s2,
            frequency_dependent: tide.frequency_dependent,
            tide_system: tide_system_code(tide.tide_system),
        }
    }
}

/// The tides that options state; NULL states the defaults.
unsafe fn tide_from_c(
    op: &str,
    options: *const SidereonSolidEarthTideOptions,
) -> Result<SolidEarthTideGravity, SidereonStatus> {
    let Some(options) = options.as_ref() else {
        return Ok(SolidEarthTideGravity::default());
    };
    for (value, name) in [
        (options.mu_earth_km3_s2, "mu_earth_km3_s2"),
        (options.reference_radius_km, "reference_radius_km"),
        (options.gm_sun_km3_s2, "gm_sun_km3_s2"),
        (options.gm_moon_km3_s2, "gm_moon_km3_s2"),
    ] {
        if !(value.is_finite() && value > 0.0) {
            return Err(extra_invalid_arg(
                op,
                format!("{name} must be finite and above 0"),
            ));
        }
    }
    let mut tide = SolidEarthTideGravity::new(
        options.mu_earth_km3_s2,
        options.reference_radius_km,
        options.gm_sun_km3_s2,
        options.gm_moon_km3_s2,
    );
    tide.frequency_dependent = options.frequency_dependent;
    tide.tide_system = gravity_tide_system_from_c(op, options.tide_system)?;
    Ok(tide)
}

/// Fill *out with the constants of the EGM96 field, the corrections by frequency on, and a
/// tide-free field.
///
/// Safety: out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_tide_options_init(
    out: *mut SidereonSolidEarthTideOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_solid_earth_tide_options_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out")).write(SolidEarthTideGravity::default().into());
        SidereonStatus::Ok
    })
}

/// Fill *out with the defaults and the gravitational parameter, the reference radius and
/// the tide system of a gravity field, for the tides that go with it.
///
/// Safety: gravity is live; out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_tide_options_for_geopotential(
    gravity: *const SidereonSphericalHarmonicGravity,
    out: *mut SidereonSolidEarthTideOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_solid_earth_tide_options_for_geopotential";
    clear_outputs!([out], [gravity]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let gravity = c_try!(require_ref(gravity, OP, "gravity"));
        out.write(SolidEarthTideGravity::for_geopotential(&gravity.inner).into());
        SidereonStatus::Ok
    })
}

/// Create the solid Earth tide gravity model with own constants. NULL options are the
/// defaults.
///
/// Safety: options is NULL or points to a SidereonSolidEarthTideOptions; out is writable
/// handle storage. Release the handle with sidereon_force_model_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_tide_gravity_new_with_options(
    options: *const SidereonSolidEarthTideOptions,
    out: *mut *mut SidereonForceModel,
) -> SidereonStatus {
    const OP: &str = "sidereon_solid_earth_tide_gravity_new_with_options";
    clear_outputs!([out], [options]);
    write_guarded_force_model(
        OP,
        out,
        || Ok(()),
        || Ok(Arc::new(tide_from_c(OP, options)?)),
    )
}

fn coefficient_rows(
    rows: [SphericalHarmonicCoefficient; SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT],
) -> [SidereonSphericalHarmonicCoefficient; SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT] {
    rows.map(Into::into)
}

/// Corrections of the solid Earth tides to the fully normalized coefficients of the gravity
/// field at an epoch, with the Sun, the Moon and the Earth orientation of context. NULL
/// options are the defaults. The context has to state an Earth orientation: without one the
/// call is refused.
///
/// Safety: options is NULL or points to a SidereonSolidEarthTideOptions; context is
/// readable with live handles; out points to
/// SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT rows apart from the inputs.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_tide_coefficient_corrections_at_epoch(
    options: *const SidereonSolidEarthTideOptions,
    epoch_tdb_seconds: f64,
    context: *const SidereonPropagationContext,
    out: *mut SidereonSphericalHarmonicCoefficient,
) -> SidereonStatus {
    const OP: &str = "sidereon_solid_earth_tide_coefficient_corrections_at_epoch";
    clear_outputs!(
        [out => SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT],
        [options, context],
        [crate::context_ranges(context)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out.cast(), OP, "out"));
        let tide = c_try!(tide_from_c(OP, options));
        let context = force_context_from_c(context, PropagationContext::default());
        *out = coefficient_rows(c_try!(tide
            .coefficient_corrections_at_epoch(epoch_tdb_seconds, &context)
            .map_err(|error| map_propagation_error(OP, error))));
        SidereonStatus::Ok
    })
}

/// Corrections as sidereon_solid_earth_tide_coefficient_corrections_at_epoch from stated
/// Earth-fixed positions of the Sun and the Moon, kilometres. The corrections by frequency
/// depend on the epoch and are not in the result, whatever frequency_dependent says.
///
/// Safety: options is NULL or points to a SidereonSolidEarthTideOptions; sun_itrf_km and
/// moon_itrf_km point to three doubles; out points to
/// SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT rows.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_tide_coefficient_corrections_for_bodies(
    options: *const SidereonSolidEarthTideOptions,
    sun_itrf_km: *const f64,
    moon_itrf_km: *const f64,
    out: *mut SidereonSphericalHarmonicCoefficient,
) -> SidereonStatus {
    const OP: &str = "sidereon_solid_earth_tide_coefficient_corrections_for_bodies";
    clear_outputs!(
        [out => SIDEREON_SOLID_EARTH_TIDE_COEFFICIENT_COUNT],
        [options, sun_itrf_km => 3, moon_itrf_km => 3]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out.cast(), OP, "out"));
        let tide = c_try!(tide_from_c(OP, options));
        let sun = c_try!(read_vec3(OP, "sun_itrf_km", sun_itrf_km));
        let moon = c_try!(read_vec3(OP, "moon_itrf_km", moon_itrf_km));
        *out = coefficient_rows(c_try!(tide
            .coefficient_corrections_for_body_fixed_bodies(sun, moon)
            .map_err(|error| map_propagation_error(OP, error))));
        SidereonStatus::Ok
    })
}

/// Create the solid Earth pole tide gravity model with own constants of the Earth.
/// sidereon_solid_earth_pole_tide_gravity_new takes those of the EGM96 field.
///
/// Safety: out is writable handle storage. Release the handle with
/// sidereon_force_model_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_pole_tide_gravity_new_with_constants(
    mu_earth_km3_s2: f64,
    reference_radius_km: f64,
    out: *mut *mut SidereonForceModel,
) -> SidereonStatus {
    const OP: &str = "sidereon_solid_earth_pole_tide_gravity_new_with_constants";
    clear_outputs!([out], []);
    write_guarded_force_model(
        OP,
        out,
        || Ok(()),
        || {
            for (value, name) in [
                (mu_earth_km3_s2, "mu_earth_km3_s2"),
                (reference_radius_km, "reference_radius_km"),
            ] {
                if !(value.is_finite() && value > 0.0) {
                    return Err(extra_invalid_arg(
                        OP,
                        format!("{name} must be finite and above 0"),
                    ));
                }
            }
            Ok(Arc::new(SolidEarthPoleTideGravity::new(
                mu_earth_km3_s2,
                reference_radius_km,
            )))
        },
    )
}

/// Correction of the solid Earth pole tide to the fully normalized coefficients of degree
/// 2 and order 1 of the gravity field, from the time scales of an instant and the polar
/// motion in arcseconds. It does not depend on the constants of the field.
///
/// Safety: ts points to a SidereonTimeScales; out is writable and apart from it.
#[no_mangle]
pub unsafe extern "C" fn sidereon_solid_earth_pole_tide_coefficient_correction(
    ts: *const crate::time::SidereonTimeScales,
    xp_arcsec: f64,
    yp_arcsec: f64,
    out: *mut SidereonSphericalHarmonicCoefficient,
) -> SidereonStatus {
    const OP: &str = "sidereon_solid_earth_pole_tide_coefficient_correction";
    clear_outputs!([out], [ts]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let ts = c_try!(c_try!(require_ref(ts, OP, "ts")).to_core(OP));
        let pole = c_try!(crate::frame::polar_motion_from_arcsec(
            OP, xp_arcsec, yp_arcsec
        ));
        *out = c_try!(SolidEarthPoleTideGravity::default()
            .coefficient_correction(ts, pole)
            .map_err(|error| map_propagation_error(OP, error)))
        .into();
        SidereonStatus::Ok
    })
}
