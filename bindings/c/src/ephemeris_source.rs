//! Polymorphic ephemeris source descriptor (`SidereonEphemerisSourceRef`) and
//! `EphemerisSource::try_position_optional_clock_selected_at_j2000_s` across
//! every ephemeris source exposed by this interface.

use super::*;
use crate::precise::precise_source_error_to_status;
use crate::sbas::{sbas_solve_mode_from_c, SidereonSbasCorrectionStore};
use crate::solve_defaults::SidereonBroadcastIonosphere;
use crate::ssr::{ssr_fallback_from_c, ssr_size_policy_from_c, SidereonSsrCorrectionStore};
use crate::ssr_records::ssr_options_from_c;
use sidereon_core::astro::time::{ExactEpoch, ExactEpochQuery, Validated};
use sidereon_core::atmosphere::NequickGArithmetic;
use sidereon_core::ephemeris::PositionOptionalClock;
use sidereon_core::geometry::ObservableState;
use sidereon_core::positioning::{
    BroadcastIonosphere, ClockRelativity, EphemerisSource, NequickGArithmeticSource,
    RinexSppAssemblySource, RinexSppSource,
};
use sidereon_core::sbas::{
    SbasCorrectedEphemeris, SbasCorrectedEphemerisOwned, SbasCorrectionStore, SbasSolveMode,
};
use sidereon_core::ssr::SsrCorrectedEphemeris;
use sidereon_core::staleness::StalenessPolicy;
use std::sync::Arc;

/// ABI version for `SidereonEphemerisSourceRef`.
pub const SIDEREON_EPHEMERIS_SOURCE_REF_ABI_VERSION: u32 = 1;

/// Which ephemeris source handle a `SidereonEphemerisSourceRef` borrows.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonEphemerisSourceKind {
    /// Parsed SP3 precise ephemeris (`SidereonSp3`).
    Sp3 = 0,
    /// Broadcast navigation ephemeris (`SidereonBroadcastEphemeris`).
    Broadcast = 1,
    /// Cached precise-ephemeris interpolant (`SidereonPreciseEphemerisInterpolant`).
    PreciseInterpolant = 2,
    /// Memory-mapped precise-ephemeris artifact (`SidereonPreciseInterpolantArtifact`).
    PreciseArtifact = 3,
    /// SBAS-corrected broadcast ephemeris (`SidereonBroadcastEphemeris` + `SidereonSbasCorrectionStore`).
    /// A position solve that corrects the ionosphere takes the grid of the store too, for every
    /// satellite, where its inputs state neither a grid nor coefficients of any system and the
    /// grid is usable at reception (`sidereon_sbas_store_has_usable_iono_grid`). Eight zeros
    /// state no coefficients. A satellite outside of the grid is left out as
    /// `SIDEREON_SPP_REJECTION_REASON_SBAS_IONO_UNCOVERED`. With stated coefficients the
    /// broadcast models are used. `sidereon_spp_solution_ionosphere_models` tells what a
    /// solution took. The solve on precise products of a fallback does not take the grid.
    SbasCorrected = 4,
    /// SSR-corrected broadcast ephemeris (`SidereonBroadcastEphemeris` + `SidereonSsrCorrectionStore`).
    SsrCorrected = 5,
    /// A function of the caller (`SidereonEphemerisSourceFunctions`). It needs a
    /// `SidereonEphemerisSourceRefV2`.
    Functions = 6,
}

/// Borrowed descriptor for any ephemeris source exposed by this C ABI.
///
/// Initialize with one of the `sidereon_ephemeris_source_ref_*` constructors so
/// `abi_version` is set and unused pointers remain NULL. All handles pointed to
/// must remain live for the duration of any call that reads this descriptor.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEphemerisSourceRef {
    /// Must equal `SIDEREON_EPHEMERIS_SOURCE_REF_ABI_VERSION`.
    pub abi_version: u32,
    /// Active source variant as `SidereonEphemerisSourceKind`.
    pub kind: u32,
    /// Live `SidereonSp3` handle when `kind == Sp3`; otherwise NULL.
    pub sp3: *const SidereonSp3,
    /// Live `SidereonBroadcastEphemeris` handle when `kind` is `Broadcast`,
    /// `SbasCorrected`, or `SsrCorrected`; otherwise NULL.
    pub broadcast: *const SidereonBroadcastEphemeris,
    /// Live `SidereonPreciseEphemerisInterpolant` handle when `kind == PreciseInterpolant`.
    pub precise_interpolant: *const SidereonPreciseEphemerisInterpolant,
    /// Live `SidereonPreciseInterpolantArtifact` handle when `kind == PreciseArtifact`.
    pub precise_artifact: *const SidereonPreciseInterpolantArtifact,
    /// Live `SidereonSbasCorrectionStore` handle when `kind == SbasCorrected`.
    pub sbas_store: *const SidereonSbasCorrectionStore,
    /// SBAS geostationary satellite token when `kind == SbasCorrected`.
    pub sbas_geo_sat: SidereonSatelliteToken,
    /// SBAS solve mode (`SidereonSbasSolveMode`) when `kind == SbasCorrected`.
    pub sbas_mode: u32,
    /// Live `SidereonSsrCorrectionStore` handle when `kind == SsrCorrected`.
    pub ssr_store: *const SidereonSsrCorrectionStore,
    /// SSR staleness limit in seconds when `kind == SsrCorrected`.
    pub ssr_staleness_s: f64,
    /// SSR missing-correction action (`SidereonSsrMissingAction`) when `kind == SsrCorrected`.
    pub ssr_missing_action: u32,
    /// Whether SSR regional provider fallback is enabled when `kind == SsrCorrected`.
    pub ssr_allow_regional_provider: bool,
    /// SSR regional provider identifier when `kind == SsrCorrected`.
    pub ssr_regional_provider_id: u16,
    /// SSR correction size policy (`SidereonSsrCorrectionSizePolicy`) when `kind == SsrCorrected`.
    pub ssr_size_policy: u32,
    /// Optional `SidereonBroadcastEphemeris` context wrapping the source as
    /// `RinexSppSource::with_broadcast_context`, or NULL.
    pub rinex_broadcast_context: *const SidereonBroadcastEphemeris,
}

/// ABI version for `SidereonEphemerisSourceRefV2`, in its `base.abi_version`.
pub const SIDEREON_EPHEMERIS_SOURCE_REF_V2_ABI_VERSION: u32 = 2;

/// State of one satellite that a `SidereonEphemerisStateFunction` writes. All
/// bytes are zero when the function is called, so a value left out is not stated.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SidereonEphemerisFunctionState {
    /// Whether there is a state for this satellite and time. False leaves the
    /// satellite out as one without ephemeris.
    pub has_state: bool,
    /// Earth-fixed position, metres.
    pub position_ecef_m: [f64; 3],
    /// Whether `clock_s` is stated. A position solve needs it.
    pub has_clock: bool,
    /// Satellite clock offset, seconds, positive when the clock is ahead.
    pub clock_s: f64,
    /// Whether `velocity_ecef_m_s` is stated. Without it the velocity is taken
    /// from the positions half a second before and after.
    pub has_velocity: bool,
    /// Earth-fixed velocity, metres per second.
    pub velocity_ecef_m_s: [f64; 3],
    /// Whether `group_delay_s` is stated.
    pub has_group_delay: bool,
    /// Group delay that a single-frequency pseudorange takes, seconds.
    pub group_delay_s: f64,
    /// Whether `clock_relativity_s` is stated.
    pub has_clock_relativity: bool,
    /// Relativistic term, seconds, that a position solve adds to `clock_s`: -2 r.v
    /// over the square of the speed of light for a clock that leaves it out, as the
    /// clocks of SP3 products do. Leave it out for a clock that contains it.
    pub clock_relativity_s: f64,
    /// Variance of the range error from position and clock, square metres. 0 states
    /// no error.
    pub variance_m2: f64,
}

/// Function of the caller that gives the state of a satellite.
///
/// `sat_id` is a null-terminated satellite token such as G08, and `t_j2000_s` the
/// time in seconds since J2000 in the time scale of the source, rounded to a double.
/// `t_remainder_s` is what the rounding left out: the instant is `t_j2000_s` plus
/// `t_remainder_s`. For the dates of today it is at most 6e-8 s, in which a satellite
/// moves 0.2 mm. Take a time of the ephemeris from `t_j2000_s` first and add
/// `t_remainder_s` to the difference. It is 0 where the caller stated the time as a
/// double. `out_state` is zeroed.
///
/// Return 0, also when there is no state (`has_state` false). Any other value ends
/// the call that uses the source with `SIDEREON_STATUS_INVALID_ARGUMENT`; the value
/// is in the message.
///
/// The function is called on the thread of the caller, often many times for one
/// satellite and time, and has to give the same answer each time. It must not
/// throw a C++ exception and must not free a handle that the call uses.
pub type SidereonEphemerisStateFunction = Option<
    unsafe extern "C" fn(
        user_data: *mut std::ffi::c_void,
        sat_id: *const c_char,
        t_j2000_s: f64,
        t_remainder_s: f64,
        out_state: *mut SidereonEphemerisFunctionState,
    ) -> i32,
>;

type StatedStateFunction = unsafe extern "C" fn(
    user_data: *mut std::ffi::c_void,
    sat_id: *const c_char,
    t_j2000_s: f64,
    t_remainder_s: f64,
    out_state: *mut SidereonEphemerisFunctionState,
) -> i32;

/// An ephemeris source of the caller.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEphemerisSourceFunctions {
    /// Gives the state of a satellite. Required.
    pub state: SidereonEphemerisStateFunction,
    /// Passed to every call of `state` as it is.
    pub user_data: *mut std::ffi::c_void,
    /// Whether the clocks contain the relativistic correction. A precise point
    /// position adds the correction itself when this is false.
    pub clock_includes_relativity: bool,
    /// Whether `time_scale` is stated. The solves over RINEX observations convert
    /// the epochs of the file to it and refuse a source that states none.
    pub has_time_scale: bool,
    /// Time scale of `t_j2000_s` as a `SidereonTimeScale`.
    pub time_scale: u32,
}

/// Second generation of `SidereonEphemerisSourceRef`. The address of `base` can be
/// given to every function that takes a `const SidereonEphemerisSourceRef *`:
/// `base.abi_version` says that the fields after it are there.
///
/// Initialize it with `sidereon_ephemeris_source_ref_v2_init` or
/// `sidereon_ephemeris_source_ref_v2_functions`.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonEphemerisSourceRefV2 {
    /// The first generation, with `abi_version` set to
    /// `SIDEREON_EPHEMERIS_SOURCE_REF_V2_ABI_VERSION`.
    pub base: SidereonEphemerisSourceRef,
    /// Functions of the caller when `base.kind == Functions`; otherwise NULL.
    pub functions: *const SidereonEphemerisSourceFunctions,
    /// More options when `base.kind == SsrCorrected`, or NULL for none. Another kind is
    /// refused with them.
    pub ssr_options: *const SidereonSsrSourceOptions,
    /// Ionosphere coefficients for the position solves over the source, or NULL for those
    /// of its product. They take the place of all sets of the product, at every epoch;
    /// coefficients in the inputs of a solve come first.
    pub ionosphere: *const SidereonBroadcastIonosphere,
}

/// Position and optional clock returned by
/// `EphemerisSource::try_position_optional_clock_selected_at_j2000_s`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SidereonEphemerisPositionOptionalClock {
    /// Whether the source returned a state at this epoch.
    pub has_state: bool,
    /// Satellite ECEF position in metres, when `has_state` is true.
    pub position_ecef_m: [f64; 3],
    /// Whether a satellite clock offset is present at this epoch.
    pub has_clock: bool,
    /// Satellite clock offset in seconds, when `has_clock` is true.
    pub clock_s: f64,
    /// Whether UT1 coverage degraded during the query.
    pub degraded: bool,
}

fn empty_source_ref(kind: SidereonEphemerisSourceKind) -> SidereonEphemerisSourceRef {
    SidereonEphemerisSourceRef {
        abi_version: SIDEREON_EPHEMERIS_SOURCE_REF_ABI_VERSION,
        kind: kind as u32,
        sp3: ptr::null(),
        broadcast: ptr::null(),
        precise_interpolant: ptr::null(),
        precise_artifact: ptr::null(),
        sbas_store: ptr::null(),
        sbas_geo_sat: SidereonSatelliteToken {
            bytes: [0; SATELLITE_TOKEN_C_BYTES],
        },
        sbas_mode: 0,
        ssr_store: ptr::null(),
        ssr_staleness_s: 0.0,
        ssr_missing_action: 0,
        ssr_allow_regional_provider: false,
        ssr_regional_provider_id: 0,
        ssr_size_policy: 0,
        rinex_broadcast_context: ptr::null(),
    }
}

/// Initialize a `SidereonEphemerisSourceRef` borrowing a `SidereonSp3`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_sp3(
    sp3: *const SidereonSp3,
    out: *mut SidereonEphemerisSourceRef,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_sp3";
    clear_outputs!([out], [sp3]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let _ = c_try!(require_ref(sp3, OP, "sp3"));
        let mut r = empty_source_ref(SidereonEphemerisSourceKind::Sp3);
        r.sp3 = sp3;
        out.write(r);
        SidereonStatus::Ok
    })
}

/// Initialize a `SidereonEphemerisSourceRef` borrowing a `SidereonBroadcastEphemeris`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_broadcast(
    broadcast: *const SidereonBroadcastEphemeris,
    out: *mut SidereonEphemerisSourceRef,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_broadcast";
    clear_outputs!([out], [broadcast]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let _ = c_try!(require_ref(broadcast, OP, "broadcast"));
        let mut r = empty_source_ref(SidereonEphemerisSourceKind::Broadcast);
        r.broadcast = broadcast;
        out.write(r);
        SidereonStatus::Ok
    })
}

/// Initialize a `SidereonEphemerisSourceRef` borrowing a `SidereonPreciseEphemerisInterpolant`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_precise_interpolant(
    interpolant: *const SidereonPreciseEphemerisInterpolant,
    out: *mut SidereonEphemerisSourceRef,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_precise_interpolant";
    clear_outputs!([out], [interpolant]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let _ = c_try!(require_ref(interpolant, OP, "interpolant"));
        let mut r = empty_source_ref(SidereonEphemerisSourceKind::PreciseInterpolant);
        r.precise_interpolant = interpolant;
        out.write(r);
        SidereonStatus::Ok
    })
}

/// Initialize a `SidereonEphemerisSourceRef` borrowing a `SidereonPreciseInterpolantArtifact`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_precise_artifact(
    artifact: *const SidereonPreciseInterpolantArtifact,
    out: *mut SidereonEphemerisSourceRef,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_precise_artifact";
    clear_outputs!([out], [artifact]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let _ = c_try!(require_ref(artifact, OP, "artifact"));
        let mut r = empty_source_ref(SidereonEphemerisSourceKind::PreciseArtifact);
        r.precise_artifact = artifact;
        out.write(r);
        SidereonStatus::Ok
    })
}

/// Initialize a `SidereonEphemerisSourceRef` borrowing an SBAS-corrected source.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_sbas(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    out: *mut SidereonEphemerisSourceRef,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_sbas";
    clear_outputs!(
        [out],
        [broadcast, store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let _ = c_try!(require_ref(broadcast, OP, "broadcast"));
        let _ = c_try!(require_ref(store, OP, "store"));
        let geo = c_try!(parse_satellite_token(OP, geo_sat_id));
        let _ = c_try!(sbas_solve_mode_from_c(OP, mode));
        let mut r = empty_source_ref(SidereonEphemerisSourceKind::SbasCorrected);
        r.broadcast = broadcast;
        r.sbas_store = store;
        r.sbas_geo_sat = satellite_token(geo);
        r.sbas_mode = mode;
        out.write(r);
        SidereonStatus::Ok
    })
}

/// Initialize a `SidereonEphemerisSourceRef` borrowing an SSR-corrected source.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_ssr(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSsrCorrectionStore,
    staleness_s: f64,
    missing_action: u32,
    allow_regional_provider: bool,
    regional_provider_id: u16,
    size_policy: u32,
    out: *mut SidereonEphemerisSourceRef,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_ssr";
    clear_outputs!([out], [broadcast, store]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let _ = c_try!(require_ref(broadcast, OP, "broadcast"));
        let _ = c_try!(require_ref(store, OP, "store"));
        let _ = c_try!(ssr_fallback_from_c(
            OP,
            missing_action,
            allow_regional_provider,
            regional_provider_id,
        ));
        let _ = c_try!(ssr_size_policy_from_c(OP, size_policy));
        let mut r = empty_source_ref(SidereonEphemerisSourceKind::SsrCorrected);
        r.broadcast = broadcast;
        r.ssr_store = store;
        r.ssr_staleness_s = staleness_s;
        r.ssr_missing_action = missing_action;
        r.ssr_allow_regional_provider = allow_regional_provider;
        r.ssr_regional_provider_id = regional_provider_id;
        r.ssr_size_policy = size_policy;
        out.write(r);
        SidereonStatus::Ok
    })
}

/// `sidereon_ephemeris_source_ref_ssr` with the largest age of a correction that the store
/// takes at the time of this call (`sidereon_ssr_store_staleness_s`).
///
/// Safety: as sidereon_ephemeris_source_ref_ssr.
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_ssr_with_store_staleness(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSsrCorrectionStore,
    missing_action: u32,
    allow_regional_provider: bool,
    regional_provider_id: u16,
    size_policy: u32,
    out: *mut SidereonEphemerisSourceRef,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_ssr_with_store_staleness";
    clear_outputs!([out], [broadcast, store]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out"));
        let staleness_s = c_try!(require_ref(store, OP, "store"))
            .inner
            .staleness()
            .max_staleness_s;
        sidereon_ephemeris_source_ref_ssr(
            broadcast,
            store,
            staleness_s,
            missing_action,
            allow_regional_provider,
            regional_provider_id,
            size_policy,
            out,
        )
    })
}

/// Initialize a `SidereonEphemerisSourceRefV2` with the source that a
/// `SidereonEphemerisSourceRef` describes. Its handles are borrowed likewise.
///
/// Safety: source must point to an initialized SidereonEphemerisSourceRef; out must
/// point to a SidereonEphemerisSourceRefV2 that does not overlap it.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_v2_init(
    source: *const SidereonEphemerisSourceRef,
    out: *mut SidereonEphemerisSourceRefV2,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_v2_init";
    clear_outputs!([out], [source]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let source = c_try!(require_ref(source, OP, "source"));
        c_try!(validate_source_ref_version(OP, source));
        let value = source_ref_v2(source).copied().unwrap_or_else(|| {
            let mut base = *source;
            base.abi_version = SIDEREON_EPHEMERIS_SOURCE_REF_V2_ABI_VERSION;
            SidereonEphemerisSourceRefV2 {
                base,
                functions: ptr::null(),
                ssr_options: ptr::null(),
                ionosphere: ptr::null(),
            }
        });
        out.write(value);
        SidereonStatus::Ok
    })
}

/// Initialize a `SidereonEphemerisSourceRefV2` with functions of the caller.
///
/// Safety: functions must point to a SidereonEphemerisSourceFunctions that stays in
/// place while the reference is used; out must point to a
/// SidereonEphemerisSourceRefV2.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_v2_functions(
    functions: *const SidereonEphemerisSourceFunctions,
    out: *mut SidereonEphemerisSourceRefV2,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_v2_functions";
    clear_outputs!([out], [functions]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_uninit_out(out, OP, "out"));
        let stated = c_try!(require_ref(functions, OP, "functions"));
        if stated.state.is_none() {
            set_last_error(format!("{OP}: null functions.state"));
            return SidereonStatus::NullPointer;
        }
        if stated.has_time_scale {
            c_try!(time_scale_from_c_code(
                OP,
                "functions.time_scale",
                stated.time_scale
            ));
        }
        let mut base = empty_source_ref(SidereonEphemerisSourceKind::Functions);
        base.abi_version = SIDEREON_EPHEMERIS_SOURCE_REF_V2_ABI_VERSION;
        out.write(SidereonEphemerisSourceRefV2 {
            base,
            functions,
            ssr_options: ptr::null(),
            ionosphere: ptr::null(),
        });
        SidereonStatus::Ok
    })
}

/// Attach or clear an optional broadcast navigation context on a
/// `SidereonEphemerisSourceRef` (selecting `RinexSppSource::with_broadcast_context`
/// when non-NULL).
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_ref_set_rinex_broadcast_context(
    source: *mut SidereonEphemerisSourceRef,
    broadcast: *const SidereonBroadcastEphemeris,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_ref_set_rinex_broadcast_context";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let source = c_try!(require_mut(source, OP, "source"));
        c_try!(validate_source_ref_version(OP, source));
        source.rinex_broadcast_context = broadcast;
        SidereonStatus::Ok
    })
}

pub(crate) fn validate_source_ref_version(
    fn_name: &str,
    source: &SidereonEphemerisSourceRef,
) -> Result<(), SidereonStatus> {
    if !matches!(
        source.abi_version,
        SIDEREON_EPHEMERIS_SOURCE_REF_ABI_VERSION | SIDEREON_EPHEMERIS_SOURCE_REF_V2_ABI_VERSION
    ) {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonEphemerisSourceRef abi_version {}",
            source.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(())
}

/// The second generation of a reference, when `source` begins one.
pub(crate) unsafe fn source_ref_v2<'a>(
    source: *const SidereonEphemerisSourceRef,
) -> Option<&'a SidereonEphemerisSourceRefV2> {
    source
        .as_ref()
        .filter(|base| base.abi_version == SIDEREON_EPHEMERIS_SOURCE_REF_V2_ABI_VERSION)
        .map(|_| &*source.cast::<SidereonEphemerisSourceRefV2>())
}

/// Satellite states from a function of the caller. The first failure of the
/// function is kept, so that a call that met one never reports a result.
pub(crate) struct FunctionSource<'a> {
    functions: &'a SidereonEphemerisSourceFunctions,
    state: StatedStateFunction,
    time_scale: Option<TimeScale>,
    failure: RefCell<Option<String>>,
}

impl FunctionSource<'_> {
    fn call(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> Option<SidereonEphemerisFunctionState> {
        self.call_split(sat, t_j2000_s, 0.0)
    }

    /// Call the function at the instant of `epoch`, in two parts.
    fn call_at(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
    ) -> Option<SidereonEphemerisFunctionState> {
        let t_j2000_s = epoch.j2000_seconds();
        let remainder_s = ExactEpoch::from_binary_j2000_seconds(t_j2000_s)
            .map_or(0.0, |rounded| epoch.seconds_since_query(&rounded));
        self.call_split(sat, t_j2000_s, remainder_s)
    }

    fn call_split(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
        t_remainder_s: f64,
    ) -> Option<SidereonEphemerisFunctionState> {
        if self.failure.borrow().is_some() {
            return None;
        }
        let token = satellite_token(sat);
        let mut out = SidereonEphemerisFunctionState::default();
        let code = unsafe {
            (self.state)(
                self.functions.user_data,
                token.bytes.as_ptr(),
                t_j2000_s,
                t_remainder_s,
                &mut out,
            )
        };
        if code != 0 {
            *self.failure.borrow_mut() = Some(format!(
                "the state function returned {code} for {sat} at {t_j2000_s} s"
            ));
            return None;
        }
        if !out.has_state {
            return None;
        }
        let stated = [
            (true, out.position_ecef_m[0]),
            (true, out.position_ecef_m[1]),
            (true, out.position_ecef_m[2]),
            (out.has_clock, out.clock_s),
            (out.has_velocity, out.velocity_ecef_m_s[0]),
            (out.has_velocity, out.velocity_ecef_m_s[1]),
            (out.has_velocity, out.velocity_ecef_m_s[2]),
            (out.has_group_delay, out.group_delay_s),
            (out.has_clock_relativity, out.clock_relativity_s),
            (true, out.variance_m2),
        ];
        if stated
            .iter()
            .any(|(is_stated, value)| *is_stated && !value.is_finite())
            || out.variance_m2 < 0.0
        {
            *self.failure.borrow_mut() = Some(format!(
                "the state function gave a value that is not finite, or a negative variance, for {sat} at {t_j2000_s} s"
            ));
            return None;
        }
        Some(out)
    }

    fn check(&self, fn_name: &str) -> Result<(), SidereonStatus> {
        match self.failure.borrow_mut().take() {
            Some(message) => Err(extra_invalid_arg(fn_name, message)),
            None => Ok(()),
        }
    }

    fn relativity(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> ClockRelativity {
        stated_relativity(self.call(sat, t_j2000_s))
    }

    fn group_delay(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> Option<f64> {
        self.call(sat, t_j2000_s)
            .filter(|state| state.has_group_delay)
            .map(|state| state.group_delay_s)
    }
}

fn stated_relativity(state: Option<SidereonEphemerisFunctionState>) -> ClockRelativity {
    match state {
        Some(state) if state.has_clock_relativity => {
            ClockRelativity::Term(state.clock_relativity_s)
        }
        _ => ClockRelativity::NotApplicable,
    }
}

impl EphemerisSource for FunctionSource<'_> {
    fn try_position_clock_group_delay_selected_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
        _selection_epoch: &ExactEpochQuery,
    ) -> Result<Option<Validated<([f64; 3], f64, Option<f64>)>>, CoreError> {
        Ok(self
            .call_at(sat, epoch)
            .filter(|state| state.has_clock)
            .map(|state| {
                Validated::ok((
                    state.position_ecef_m,
                    state.clock_s,
                    state.has_group_delay.then_some(state.group_delay_s),
                ))
            }))
    }

    fn try_transmit_epoch_clock_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
        _selection_epoch: &ExactEpochQuery,
    ) -> Result<Option<Validated<f64>>, CoreError> {
        Ok(self
            .call_at(sat, epoch)
            .filter(|state| state.has_clock)
            .map(|state| Validated::ok(state.clock_s)))
    }

    fn clock_relativity_for_state_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
        _position_m: [f64; 3],
    ) -> ClockRelativity {
        stated_relativity(self.call_at(sat, epoch))
    }

    fn ephemeris_variance_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        state_epoch: &ExactEpochQuery,
        _selection_epoch: &ExactEpochQuery,
    ) -> f64 {
        self.call_at(sat, state_epoch)
            .map_or(0.0, |state| state.variance_m2)
    }

    fn position_clock_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
    ) -> Option<([f64; 3], f64)> {
        self.call(sat, t_j2000_s)
            .filter(|state| state.has_clock)
            .map(|state| (state.position_ecef_m, state.clock_s))
    }

    fn try_position_optional_clock_selected_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
        _selection_j2000_s: f64,
    ) -> Result<Option<Validated<PositionOptionalClock>>, CoreError> {
        Ok(self.call(sat, t_j2000_s).map(|state| {
            Validated::ok((
                state.position_ecef_m,
                state.has_clock.then_some(state.clock_s),
            ))
        }))
    }

    fn single_frequency_group_delay_s(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> Option<f64> {
        self.group_delay(sat, t_j2000_s)
    }

    fn clock_relativity_s(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> ClockRelativity {
        self.relativity(sat, t_j2000_s)
    }

    fn query_time_scale(&self) -> Option<TimeScale> {
        self.time_scale
    }

    fn ephemeris_variance_m2(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
        _selection_j2000_s: f64,
    ) -> f64 {
        self.call(sat, t_j2000_s)
            .map_or(0.0, |state| state.variance_m2)
    }
}

/// The positions of a source of functions, without its velocities: the engine
/// takes the velocity from them.
struct FunctionPositions<'a>(&'a FunctionSource<'a>);

impl ObservableEphemerisSource for FunctionPositions<'_> {
    fn observable_state_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
    ) -> Result<ObservableState, ObservablesError> {
        self.0.observable_state_at_j2000_s(sat, t_j2000_s)
    }
}

impl ObservableEphemerisSource for FunctionSource<'_> {
    fn observable_time_scale(&self) -> Option<TimeScale> {
        self.time_scale
    }

    fn velocity_selected_at_epoch_query(
        &self,
        sat: GnssSatelliteId,
        epoch: &ExactEpochQuery,
        selection_j2000_s: f64,
    ) -> Result<[f64; 3], ObservablesError> {
        let state = self
            .call_at(sat, epoch)
            .ok_or(ObservablesError::NoEphemeris)?;
        if state.has_velocity {
            return Ok(state.velocity_ecef_m_s);
        }
        FunctionPositions(self).velocity_selected_at_epoch_query(sat, epoch, selection_j2000_s)
    }

    fn observable_state_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
    ) -> Result<ObservableState, ObservablesError> {
        self.call(sat, t_j2000_s)
            .map(|state| ObservableState {
                position_ecef_m: state.position_ecef_m,
                clock_s: state.has_clock.then_some(state.clock_s),
            })
            .ok_or(ObservablesError::NoEphemeris)
    }

    fn velocity_at_j2000_s(
        &self,
        sat: GnssSatelliteId,
        t_j2000_s: f64,
    ) -> Option<Result<[f64; 3], ObservablesError>> {
        self.call(sat, t_j2000_s)
            .filter(|state| state.has_velocity)
            .map(|state| Ok(state.velocity_ecef_m_s))
    }

    fn clock_includes_relativity(&self) -> bool {
        self.functions.clock_includes_relativity
    }

    fn single_frequency_group_delay_s(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> Option<f64> {
        self.group_delay(sat, t_j2000_s)
    }

    fn clock_relativity_s(&self, sat: GnssSatelliteId, t_j2000_s: f64) -> ClockRelativity {
        self.relativity(sat, t_j2000_s)
    }
}

/// What an SBAS-corrected source was made of.
pub(crate) struct SbasParts<'a> {
    broadcast: &'a Arc<BroadcastEphemeris>,
    store: &'a SbasCorrectionStore,
    geo: GnssSatelliteId,
    mode: SbasSolveMode,
}

impl SbasParts<'_> {
    pub(crate) fn broadcast(&self) -> &BroadcastEphemeris {
        self.broadcast
    }
}

/// The engine source behind a `SidereonEphemerisSourceRef`.
pub(crate) enum AnySource<'a> {
    Sp3(&'a Sp3),
    Broadcast(&'a BroadcastEphemeris),
    Interpolant(&'a PreciseEphemerisInterpolant),
    Artifact(&'a MmapPreciseEphemerisInterpolant<'static>),
    Sbas(SbasParts<'a>, SbasCorrectedEphemeris<'a>),
    /// With the place for the mark of the long-term UT1, or NULL.
    Ssr(&'a BroadcastEphemeris, SsrCorrectedEphemeris<'a>, *mut u32),
    Functions(FunctionSource<'a>),
    /// Any of the others with the ionosphere coefficients of the caller.
    Ionosphere(Box<IonosphereSource<'a>>),
}

/// Evaluate `$body` with `$source` bound to the concrete engine source, for
/// engine functions that are generic over it.
macro_rules! on_source {
    ($any:expr, |$source:ident| $body:expr) => {{
        use $crate::ephemeris_source::AnySource;
        match $any {
            AnySource::Sp3(inner) => {
                let $source = *inner;
                $body
            }
            AnySource::Broadcast(inner) => {
                let $source = *inner;
                $body
            }
            AnySource::Interpolant(inner) => {
                let $source = *inner;
                $body
            }
            AnySource::Artifact(inner) => {
                let $source = *inner;
                $body
            }
            AnySource::Sbas(_, $source) => $body,
            AnySource::Ssr(_, $source, _) => $body,
            AnySource::Functions($source) => $body,
            AnySource::Ionosphere(stated) => {
                let $source = stated.source();
                $body
            }
        }
    }};
}
pub(crate) use on_source;

/// The interfaces that every source has.
pub(crate) trait BothSources: EphemerisSource + ObservableEphemerisSource {}
impl<S: EphemerisSource + ObservableEphemerisSource> BothSources for S {}

type WithIonosphere<'a, S> = NequickGArithmeticSource<'a, S>;

/// A source with the ionosphere coefficients of the caller.
pub(crate) struct IonosphereSource<'a> {
    /// Refers to `product`, which it does not outlive.
    source: WithIonosphere<'a, dyn BothSources + 'a>,
    /// From `Box::into_raw`; released by `Drop`.
    product: *mut AnySource<'a>,
    sets: BroadcastIonosphere,
}

impl Drop for IonosphereSource<'_> {
    fn drop(&mut self) {
        // SAFETY: `product` comes from `Box::into_raw` and is released once. `source` is
        // not used after this and has no destructor.
        drop(unsafe { Box::from_raw(self.product) });
    }
}

impl<'a> IonosphereSource<'a> {
    fn new(product: AnySource<'a>, sets: BroadcastIonosphere) -> Self {
        let product = Box::into_raw(Box::new(product));
        // SAFETY: the place stays allocated and unmoved until `Drop`, nothing changes it
        // meanwhile, and `source` leaves this structure only for its own lifetime.
        let both: &'a (dyn BothSources + 'a) = unsafe { (*product).both() };
        Self {
            source: with_ionosphere(both, sets),
            product,
            sets,
        }
    }

    pub(crate) fn source<'s>(&'s self) -> &'s WithIonosphere<'s, dyn BothSources + 's>
    where
        'a: 's,
    {
        &self.source
    }

    fn product(&self) -> &AnySource<'a> {
        // SAFETY: allocated until `Drop`, and never changed.
        unsafe { &*self.product }
    }

    pub(crate) fn over<'s, S: ?Sized>(&self, source: &'s S) -> WithIonosphere<'s, S> {
        with_ionosphere(source, self.sets)
    }
}

fn with_ionosphere<S: ?Sized>(source: &S, sets: BroadcastIonosphere) -> WithIonosphere<'_, S> {
    NequickGArithmeticSource::new(source, NequickGArithmetic::default())
        .with_broadcast_ionosphere(sets)
}

impl<'a> AnySource<'a> {
    pub(crate) fn both(&self) -> &(dyn BothSources + '_) {
        on_source!(self, |source| source)
    }

    /// The source without the ionosphere coefficients of the caller.
    pub(crate) fn product(&self) -> &AnySource<'a> {
        match self {
            AnySource::Ionosphere(stated) => stated.product(),
            other => other,
        }
    }
}

impl AnySource<'_> {
    pub(crate) fn ephemeris(&self) -> &dyn EphemerisSource {
        on_source!(self, |source| source)
    }

    pub(crate) fn observable(&self) -> &dyn ObservableEphemerisSource {
        on_source!(self, |source| source)
    }

    /// Whether the source can be read by several threads. Functions of the
    /// caller are called on the thread of the call only.
    pub(crate) fn is_shared(&self) -> bool {
        !matches!(self.product(), AnySource::Functions(_))
    }

    /// Run `body` with the source in its form for several threads. None for a
    /// source that has none.
    pub(crate) fn with_shared<T>(
        &self,
        body: impl FnOnce(&(dyn EphemerisSource + Sync)) -> T,
    ) -> Option<T> {
        let mut body = Some(body);
        let mut result = None;
        self.visit_shared(&mut |source| {
            if let Some(body) = body.take() {
                result = Some(body(source));
            }
        });
        result
    }

    fn visit_shared(&self, visit: &mut dyn FnMut(&(dyn EphemerisSource + Sync))) {
        match self {
            AnySource::Sp3(source) => visit(*source),
            AnySource::Broadcast(source) => visit(*source),
            AnySource::Interpolant(source) => visit(*source),
            AnySource::Artifact(source) => visit(*source),
            AnySource::Sbas(parts, _) => visit(
                &SbasCorrectedEphemerisOwned::new(
                    parts.broadcast.clone(),
                    Arc::new(parts.store.clone()),
                    parts.geo,
                )
                .with_mode(parts.mode),
            ),
            AnySource::Ssr(_, source, _) => visit(source),
            AnySource::Functions(_) => {}
            AnySource::Ionosphere(stated) => stated
                .product()
                .visit_shared(&mut |source| visit(&stated.over(source))),
        }
    }

    /// The satellites the source has states of, in their order in the source.
    /// None for a source of functions, which cannot list them.
    pub(crate) fn satellites(&self) -> Option<Vec<GnssSatelliteId>> {
        match self {
            AnySource::Sp3(sp3) => Some(sp3.satellites().to_vec()),
            AnySource::Broadcast(broadcast) | AnySource::Ssr(broadcast, _, _) => {
                Some(broadcast_satellites(broadcast))
            }
            AnySource::Sbas(parts, _) => Some(broadcast_satellites(parts.broadcast)),
            AnySource::Interpolant(interpolant) => Some(interpolant.satellites().collect()),
            AnySource::Artifact(artifact) => Some(artifact.satellites().to_vec()),
            AnySource::Functions(_) => None,
            AnySource::Ionosphere(stated) => stated.product().satellites(),
        }
    }
}

/// The satellites that a broadcast product has records of, in ascending order.
fn broadcast_satellites(broadcast: &BroadcastEphemeris) -> Vec<GnssSatelliteId> {
    let mut satellites = BTreeSet::new();
    satellites.extend(broadcast.records().iter().map(|record| record.satellite_id));
    satellites.extend(
        broadcast
            .modern_records()
            .iter()
            .map(|record| record.satellite_id),
    );
    satellites.extend(
        broadcast
            .glonass_records()
            .iter()
            .map(|record| record.satellite_id),
    );
    satellites.extend(
        broadcast
            .sbas_records()
            .iter()
            .map(|record| record.satellite_id),
    );
    satellites.into_iter().collect()
}

unsafe fn any_source<'a>(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
) -> Result<AnySource<'a>, SidereonStatus> {
    let product = product_source(fn_name, source)?;
    Ok(
        match source_ref_v2(source).and_then(|source| source.ionosphere.as_ref()) {
            Some(sets) => {
                let sets = crate::solve_defaults::ionosphere_from_c(fn_name, sets)?;
                AnySource::Ionosphere(Box::new(IonosphereSource::new(product, sets)))
            }
            None => product,
        },
    )
}

unsafe fn product_source<'a>(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
) -> Result<AnySource<'a>, SidereonStatus> {
    let extension = source_ref_v2(source);
    let source: &'a SidereonEphemerisSourceRef = require_ref(source, fn_name, "source")?;
    validate_source_ref_version(fn_name, source)?;
    let ssr_options = extension.and_then(|source| source.ssr_options.as_ref());
    if ssr_options.is_some() && source.kind != SidereonEphemerisSourceKind::SsrCorrected as u32 {
        return Err(extra_invalid_arg(
            fn_name,
            "source.ssr_options is stated for a source that is not SSR-corrected",
        ));
    }
    match source.kind {
        k if k == SidereonEphemerisSourceKind::Sp3 as u32 => {
            let sp3 = require_ref(source.sp3, fn_name, "source.sp3")?;
            Ok(AnySource::Sp3(&sp3.inner))
        }
        k if k == SidereonEphemerisSourceKind::Broadcast as u32 => {
            let bcast = require_ref(source.broadcast, fn_name, "source.broadcast")?;
            Ok(AnySource::Broadcast(bcast.inner.as_ref()))
        }
        k if k == SidereonEphemerisSourceKind::PreciseInterpolant as u32 => {
            let interp = require_ref(
                source.precise_interpolant,
                fn_name,
                "source.precise_interpolant",
            )?;
            Ok(AnySource::Interpolant(&interp.inner))
        }
        k if k == SidereonEphemerisSourceKind::PreciseArtifact as u32 => {
            let artifact =
                require_ref(source.precise_artifact, fn_name, "source.precise_artifact")?;
            Ok(AnySource::Artifact(&artifact.inner))
        }
        k if k == SidereonEphemerisSourceKind::SbasCorrected as u32 => {
            let bcast = require_ref(source.broadcast, fn_name, "source.broadcast")?;
            let store = require_ref(source.sbas_store, fn_name, "source.sbas_store")?;
            let geo = parse_satellite_token(fn_name, source.sbas_geo_sat.bytes.as_ptr())?;
            let mode = sbas_solve_mode_from_c(fn_name, source.sbas_mode)?;
            Ok(AnySource::Sbas(
                SbasParts {
                    broadcast: &bcast.inner,
                    store: &store.inner,
                    geo,
                    mode,
                },
                SbasCorrectedEphemeris::new(bcast.inner.as_ref(), &store.inner, geo)
                    .with_mode(mode),
            ))
        }
        k if k == SidereonEphemerisSourceKind::SsrCorrected as u32 => {
            let bcast = require_ref(source.broadcast, fn_name, "source.broadcast")?;
            let store = require_ref(source.ssr_store, fn_name, "source.ssr_store")?;
            let fallback = ssr_fallback_from_c(
                fn_name,
                source.ssr_missing_action,
                source.ssr_allow_regional_provider,
                source.ssr_regional_provider_id,
            )?;
            let size_policy = ssr_size_policy_from_c(fn_name, source.ssr_size_policy)?;
            let mut corrected = SsrCorrectedEphemeris::new(bcast.inner.as_ref(), &store.inner)
                .with_staleness(StalenessPolicy::seconds(source.ssr_staleness_s))
                .with_fallback(fallback)
                .with_correction_size_policy(size_policy);
            let mut ut1_departure = ptr::null_mut();
            if let Some(options) = ssr_options {
                let options = ssr_options_from_c(fn_name, options)?;
                for provider in options.regional_providers {
                    corrected = corrected.allow_regional_provider(provider);
                }
                if let Some(antex) = options.satellite_antennas {
                    corrected = corrected.with_satellite_antennas(&antex.inner);
                }
                corrected = corrected
                    .with_satellite_attitude(options.attitude)
                    .with_validity(options.validity);
                ut1_departure = options.ut1_departure;
            }
            Ok(AnySource::Ssr(
                bcast.inner.as_ref(),
                corrected,
                ut1_departure,
            ))
        }
        k if k == SidereonEphemerisSourceKind::Functions as u32 && extension.is_some() => {
            let functions = extension.map_or(ptr::null(), |source| source.functions);
            let functions: &'a SidereonEphemerisSourceFunctions =
                require_ref(functions, fn_name, "source.functions")?;
            let Some(state) = functions.state else {
                set_last_error(format!("{fn_name}: null source.functions.state"));
                return Err(SidereonStatus::NullPointer);
            };
            let time_scale = if functions.has_time_scale {
                Some(time_scale_from_c_code(
                    fn_name,
                    "source.functions.time_scale",
                    functions.time_scale,
                )?)
            } else {
                None
            };
            Ok(AnySource::Functions(FunctionSource {
                functions,
                state,
                time_scale,
                failure: RefCell::new(None),
            }))
        }
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonEphemerisSourceKind {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

/// Run `body` over the source and fail the call when a function of the caller
/// failed meanwhile, whatever `body` made of the missing state. Writes the mark of
/// the long-term UT1 that an SSR-corrected source used.
unsafe fn checked<T>(
    fn_name: &str,
    any: &AnySource<'_>,
    body: impl FnOnce(&AnySource<'_>) -> T,
) -> Result<T, SidereonStatus> {
    let value = body(any);
    match any.product() {
        AnySource::Functions(functions) => functions.check(fn_name)?,
        AnySource::Ssr(_, corrected, ut1_departure) => {
            if let (Some(out), Some(reason)) = (ut1_departure.as_mut(), corrected.ut1_departure()) {
                *out = degrade_reason_to_c(reason) as u32;
            }
        }
        _ => {}
    }
    Ok(value)
}

impl RinexSppAssemblySource for FunctionSource<'_> {
    /// Functions of the caller bring no ionosphere coefficients and no GLONASS
    /// channels.
    fn rinex_spp_broadcast_corrections(
        &self,
    ) -> sidereon_core::positioning::RinexSppBroadcastCorrections {
        Default::default()
    }

    fn rinex_spp_receive_time_scale(&self) -> Option<sidereon_core::astro::time::TimeScale> {
        self.time_scale
    }
}

/// The source argument of a function, for the bodies that the functions for one
/// kind of product and the ones for any source share.
#[derive(Clone, Copy)]
pub(crate) enum SourceArg {
    Sp3(*const SidereonSp3),
    Broadcast(*const SidereonBroadcastEphemeris),
    Any(*const SidereonEphemerisSourceRef),
}

impl SourceArg {
    /// The source behind the argument; NULL and a broadcast context are refused.
    pub(crate) unsafe fn open<'a>(self, fn_name: &str) -> Result<AnySource<'a>, SidereonStatus> {
        match self {
            SourceArg::Sp3(sp3) => {
                let sp3: &'a SidereonSp3 = require_ref(sp3, fn_name, "sp3")?;
                Ok(AnySource::Sp3(&sp3.inner))
            }
            SourceArg::Broadcast(broadcast) => {
                let broadcast: &'a SidereonBroadcastEphemeris =
                    require_ref(broadcast, fn_name, "broadcast")?;
                Ok(AnySource::Broadcast(broadcast.inner.as_ref()))
            }
            SourceArg::Any(source) => {
                let any = any_source(fn_name, source)?;
                reject_broadcast_context(fn_name, source)?;
                Ok(any)
            }
        }
    }

    /// Refuse an output inside the handle. The functions for any source
    /// compare their outputs with every handle of the reference beforehand.
    pub(crate) unsafe fn reject_output<O>(
        self,
        fn_name: &str,
        out: *mut O,
        out_name: &str,
    ) -> Result<(), SidereonStatus> {
        match self {
            SourceArg::Sp3(sp3) => {
                reject_output_overlaps_handle(fn_name, out, out_name, sp3, "sp3")
            }
            SourceArg::Broadcast(broadcast) => {
                reject_output_overlaps_handle(fn_name, out, out_name, broadcast, "broadcast")
            }
            SourceArg::Any(_) => Ok(()),
        }
    }
}

impl AnySource<'_> {
    /// Run `body` over the source; fails when a function of the caller failed.
    pub(crate) unsafe fn run<T>(
        &self,
        fn_name: &str,
        body: impl FnOnce(&AnySource<'_>) -> T,
    ) -> Result<T, SidereonStatus> {
        checked(fn_name, self, body)
    }
}

/// Release the handle that a body wrote before the source turned out to have
/// failed. `*out` was NULL before the body ran.
pub(crate) unsafe fn settle_handle<T>(
    out: *mut *mut T,
    result: Result<SidereonStatus, SidereonStatus>,
) -> SidereonStatus {
    result.unwrap_or_else(|status| {
        if !out.is_null() {
            free_boxed(*out);
            *out = ptr::null_mut();
        }
        status
    })
}

unsafe fn reject_broadcast_context(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
) -> Result<(), SidereonStatus> {
    if (*source).rinex_broadcast_context.is_null() {
        return Ok(());
    }
    set_last_error(format!(
        "{fn_name}: rinex_broadcast_context is not supported for observable ephemeris sources"
    ));
    Err(SidereonStatus::InvalidArgument)
}

/// Execute `body` over any source, without a broadcast context: the engine
/// functions that read observable states have no use for one.
pub(crate) unsafe fn with_source<T>(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
    body: impl FnOnce(&AnySource<'_>) -> Result<T, SidereonStatus>,
) -> Result<T, SidereonStatus> {
    let any = any_source(fn_name, source)?;
    reject_broadcast_context(fn_name, source)?;
    checked(fn_name, &any, body)?
}

/// Execute `f` with a `&dyn EphemerisSource` corresponding to `source`.
/// When `source.rinex_broadcast_context` is non-NULL, wraps the base source in
/// `RinexSppSource::with_broadcast_context`.
pub(crate) unsafe fn with_ephemeris_source<R>(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
    f: impl FnOnce(&dyn EphemerisSource) -> R,
) -> Result<R, SidereonStatus> {
    let any = any_source(fn_name, source)?;
    let context = (*source).rinex_broadcast_context.as_ref();
    checked(fn_name, &any, |any| match (context, any) {
        (Some(context), any) => {
            let product = RinexSppSource::with_broadcast_context(
                any.product().ephemeris(),
                context.inner.as_ref(),
            );
            match any {
                AnySource::Ionosphere(stated) => f(&stated.over(&product)),
                _ => f(&product),
            }
        }
        (None, any) => f(any.ephemeris()),
    })
}

/// Visitor trait for generic `EphemerisSource + ObservableEphemerisSource` entry points
/// (such as `solve_ppp_auto_init_*`).
pub(crate) trait ObservableSourceVisitor<R> {
    fn visit<S>(self, source: &S) -> R
    where
        S: EphemerisSource + ObservableEphemerisSource;
}

pub(crate) unsafe fn with_observable_ephemeris_source<R, V: ObservableSourceVisitor<R>>(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
    visitor: V,
) -> Result<R, SidereonStatus> {
    with_source(fn_name, source, |any| {
        Ok(on_source!(any, |source| visitor.visit(source)))
    })
}

/// Visitor trait for `RinexSppAssemblySource` (`BroadcastEphemeris`, `Sp3`, and
/// `RinexSppSource` over any `EphemerisSource`).
pub(crate) trait RinexSppSourceVisitor<R> {
    fn visit<S: EphemerisSource + RinexSppAssemblySource>(self, source: &S) -> R;
}

pub(crate) unsafe fn with_rinex_spp_assembly_source<R, V: RinexSppSourceVisitor<R>>(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
    visitor: V,
) -> Result<R, SidereonStatus> {
    let any = any_source(fn_name, source)?;
    let context = (*source).rinex_broadcast_context.as_ref();
    checked(fn_name, &any, |any| {
        let stated = match any {
            AnySource::Ionosphere(stated) => Some(stated.as_ref()),
            _ => None,
        };
        let product = any.product();
        match (context, product) {
            (Some(context), _) => visit_rinex(
                visitor,
                stated,
                &RinexSppSource::with_broadcast_context(
                    product.ephemeris(),
                    context.inner.as_ref(),
                ),
            ),
            (None, AnySource::Broadcast(broadcast)) => visit_rinex(visitor, stated, *broadcast),
            (None, AnySource::Sp3(sp3)) => visit_rinex(visitor, stated, *sp3),
            (None, _) => visit_rinex(visitor, stated, &RinexSppSource::new(product.ephemeris())),
        }
    })
}

fn visit_rinex<R, V: RinexSppSourceVisitor<R>, S: EphemerisSource + RinexSppAssemblySource>(
    visitor: V,
    stated: Option<&IonosphereSource<'_>>,
    source: &S,
) -> R {
    match stated {
        Some(stated) => visitor.visit(&stated.over(source)),
        None => visitor.visit(source),
    }
}

pub(crate) unsafe fn position_optional_clock_selected_at_j2000_s_common<
    S: EphemerisSource + ?Sized,
>(
    fn_name: &str,
    source: &S,
    sat_id: *const c_char,
    t_j2000_s: f64,
    selection_j2000_s: f64,
    out: *mut SidereonEphemerisPositionOptionalClock,
) -> SidereonStatus {
    let out = c_try!(require_out(out, fn_name, "out"));
    *out = SidereonEphemerisPositionOptionalClock::default();
    record_degrade_reason(None);
    let satellite = c_try!(parse_satellite_token(fn_name, sat_id));
    let state = c_try!(guard_core(
        || {
            EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
                source,
                satellite,
                t_j2000_s,
                selection_j2000_s,
            )
        },
        |error| precise_source_error_to_status(fn_name, error),
    ));
    if let Some(state) = state {
        record_degrade_reason(state.degraded);
        *out = SidereonEphemerisPositionOptionalClock {
            has_state: true,
            position_ecef_m: state.value.0,
            has_clock: state.value.1.is_some(),
            clock_s: state.value.1.unwrap_or_default(),
            degraded: state.degraded.is_some(),
        };
    }
    SidereonStatus::Ok
}

/// Evaluate satellite position and optional clock at `t_j2000_s` (using
/// `selection_j2000_s` for ephemeris selection) from any
/// `SidereonEphemerisSourceRef`
/// (`EphemerisSource::try_position_optional_clock_selected_at_j2000_s`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_ephemeris_source_position_optional_clock_selected_at_j2000_s(
    source: *const SidereonEphemerisSourceRef,
    sat_id: *const c_char,
    t_j2000_s: f64,
    selection_j2000_s: f64,
    out: *mut SidereonEphemerisPositionOptionalClock,
) -> SidereonStatus {
    const OP: &str = "sidereon_ephemeris_source_position_optional_clock_selected_at_j2000_s";
    crate::engine_error::engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_ptr = out;
        if let Ok(out_ref) = require_out(out_ptr, OP, "out") {
            *out_ref = SidereonEphemerisPositionOptionalClock::default();
        }
        match with_ephemeris_source(OP, source, |eph| {
            position_optional_clock_selected_at_j2000_s_common(
                OP,
                eph,
                sat_id,
                t_j2000_s,
                selection_j2000_s,
                out_ptr,
            )
        }) {
            Ok(status) => status,
            Err(status) => {
                if let Some(out) = out_ptr.as_mut() {
                    *out = SidereonEphemerisPositionOptionalClock::default();
                }
                status
            }
        }
    })
}

/// Evaluate satellite position and optional clock at `t_j2000_s` from an SP3
/// product (`EphemerisSource::try_position_optional_clock_selected_at_j2000_s`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_sp3_source_position_optional_clock_selected_at_j2000_s(
    sp3: *const SidereonSp3,
    sat_id: *const c_char,
    t_j2000_s: f64,
    selection_j2000_s: f64,
    out: *mut SidereonEphemerisPositionOptionalClock,
) -> SidereonStatus {
    const OP: &str = "sidereon_sp3_source_position_optional_clock_selected_at_j2000_s";
    clear_outputs!(
        [out],
        [sp3],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let sp3 = c_try!(require_ref(sp3, OP, "sp3"));
        position_optional_clock_selected_at_j2000_s_common(
            OP,
            &sp3.inner,
            sat_id,
            t_j2000_s,
            selection_j2000_s,
            out,
        )
    })
}

/// Evaluate satellite position and optional clock at `t_j2000_s` from a broadcast
/// ephemeris (`EphemerisSource::try_position_optional_clock_selected_at_j2000_s`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_broadcast_position_optional_clock_selected_at_j2000_s(
    broadcast: *const SidereonBroadcastEphemeris,
    sat_id: *const c_char,
    t_j2000_s: f64,
    selection_j2000_s: f64,
    out: *mut SidereonEphemerisPositionOptionalClock,
) -> SidereonStatus {
    const OP: &str = "sidereon_broadcast_position_optional_clock_selected_at_j2000_s";
    clear_outputs!(
        [out],
        [broadcast],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        position_optional_clock_selected_at_j2000_s_common(
            OP,
            broadcast.inner.as_ref(),
            sat_id,
            t_j2000_s,
            selection_j2000_s,
            out,
        )
    })
}

/// Evaluate satellite position and optional clock at `t_j2000_s` from a cached
/// precise-ephemeris interpolant
/// (`EphemerisSource::try_position_optional_clock_selected_at_j2000_s`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_interpolant_position_optional_clock_selected_at_j2000_s(
    interpolant: *const SidereonPreciseEphemerisInterpolant,
    sat_id: *const c_char,
    t_j2000_s: f64,
    selection_j2000_s: f64,
    out: *mut SidereonEphemerisPositionOptionalClock,
) -> SidereonStatus {
    const OP: &str = "sidereon_precise_interpolant_position_optional_clock_selected_at_j2000_s";
    clear_outputs!(
        [out],
        [interpolant],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let interpolant = c_try!(require_ref(interpolant, OP, "interpolant"));
        position_optional_clock_selected_at_j2000_s_common(
            OP,
            &interpolant.inner,
            sat_id,
            t_j2000_s,
            selection_j2000_s,
            out,
        )
    })
}

/// Evaluate satellite position and optional clock at `t_j2000_s` from a
/// memory-mapped precise-ephemeris artifact
/// (`EphemerisSource::try_position_optional_clock_selected_at_j2000_s`).
#[no_mangle]
pub unsafe extern "C" fn sidereon_precise_artifact_source_position_optional_clock_selected_at_j2000_s(
    artifact: *const SidereonPreciseInterpolantArtifact,
    sat_id: *const c_char,
    t_j2000_s: f64,
    selection_j2000_s: f64,
    out: *mut SidereonEphemerisPositionOptionalClock,
) -> SidereonStatus {
    const OP: &str = "sidereon_precise_artifact_source_position_optional_clock_selected_at_j2000_s";
    clear_outputs!(
        [out],
        [artifact],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let artifact = c_try!(require_ref(artifact, OP, "artifact"));
        position_optional_clock_selected_at_j2000_s_common(
            OP,
            &artifact.inner,
            sat_id,
            t_j2000_s,
            selection_j2000_s,
            out,
        )
    })
}

/// Evaluate satellite position and optional clock at `t_j2000_s` from an
/// SBAS-corrected broadcast ephemeris
/// (`EphemerisSource::try_position_optional_clock_selected_at_j2000_s`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_sbas_position_optional_clock_selected_at_j2000_s(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSbasCorrectionStore,
    geo_sat_id: *const c_char,
    mode: u32,
    sat_id: *const c_char,
    t_j2000_s: f64,
    selection_j2000_s: f64,
    out: *mut SidereonEphemerisPositionOptionalClock,
) -> SidereonStatus {
    const OP: &str = "sidereon_sbas_position_optional_clock_selected_at_j2000_s";
    clear_outputs!(
        [out],
        [broadcast, store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [geo_sat_id, sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let store = c_try!(require_ref(store, OP, "store"));
        let geo = c_try!(parse_satellite_token(OP, geo_sat_id));
        let mode = c_try!(sbas_solve_mode_from_c(OP, mode));
        let corrected = SbasCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner, geo)
            .with_mode(mode);
        position_optional_clock_selected_at_j2000_s_common(
            OP,
            &corrected,
            sat_id,
            t_j2000_s,
            selection_j2000_s,
            out,
        )
    })
}

/// Evaluate satellite position and optional clock at `t_j2000_s` from an
/// SSR-corrected broadcast ephemeris
/// (`EphemerisSource::try_position_optional_clock_selected_at_j2000_s`).
#[allow(clippy::too_many_arguments)]
#[no_mangle]
pub unsafe extern "C" fn sidereon_ssr_position_optional_clock_selected_at_j2000_s(
    broadcast: *const SidereonBroadcastEphemeris,
    store: *const SidereonSsrCorrectionStore,
    sat_id: *const c_char,
    t_j2000_s: f64,
    selection_j2000_s: f64,
    staleness_s: f64,
    missing_action: u32,
    allow_regional_provider: bool,
    regional_provider_id: u16,
    size_policy: u32,
    out: *mut SidereonEphemerisPositionOptionalClock,
) -> SidereonStatus {
    const OP: &str = "sidereon_ssr_position_optional_clock_selected_at_j2000_s";
    clear_outputs!(
        [out],
        [broadcast, store],
        [crate::text_ranges(
            crate::MAX_SATELLITE_TOKEN_BYTES,
            [sat_id]
        )]
    );
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let broadcast = c_try!(require_ref(broadcast, OP, "broadcast"));
        let store = c_try!(require_ref(store, OP, "store"));
        let fallback = c_try!(ssr_fallback_from_c(
            OP,
            missing_action,
            allow_regional_provider,
            regional_provider_id,
        ));
        let size_policy = c_try!(ssr_size_policy_from_c(OP, size_policy));
        let corrected = SsrCorrectedEphemeris::new(broadcast.inner.as_ref(), &store.inner)
            .with_staleness(StalenessPolicy::seconds(staleness_s))
            .with_fallback(fallback)
            .with_correction_size_policy(size_policy);
        position_optional_clock_selected_at_j2000_s_common(
            OP,
            &corrected,
            sat_id,
            t_j2000_s,
            selection_j2000_s,
            out,
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::MaybeUninit;

    fn assert_opt_clock_matches(
        got: SidereonEphemerisPositionOptionalClock,
        expected: Option<sidereon_core::astro::time::Validated<([f64; 3], Option<f64>)>>,
    ) {
        match expected {
            None => assert!(!got.has_state),
            Some(v) => {
                assert!(got.has_state);
                assert_eq!(
                    got.position_ecef_m.map(f64::to_bits),
                    v.value.0.map(f64::to_bits)
                );
                assert_eq!(got.has_clock, v.value.1.is_some());
                if let Some(c) = v.value.1 {
                    assert_eq!(got.clock_s.to_bits(), c.to_bits());
                }
                assert_eq!(got.degraded, v.degraded.is_some());
            }
        }
    }

    #[test]
    fn position_optional_clock_matches_engine_across_sources_including_clockless_sp3() {
        let sp3_bytes =
            include_bytes!("../tests/fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3");
        let sp3 = Sp3::parse(sp3_bytes).expect("parse SP3");
        let t = sp3.epochs_j2000_seconds()[10];
        let sat: GnssSatelliteId = "G01".parse().expect("G01");

        // 1. SP3 with clock.
        let sp3_handle = SidereonSp3::new(sp3.clone());
        let expected_sp3 =
            EphemerisSource::try_position_optional_clock_selected_at_j2000_s(&sp3, sat, t, t)
                .expect("core sp3");
        let mut got = SidereonEphemerisPositionOptionalClock::default();
        assert_eq!(
            unsafe {
                sidereon_sp3_source_position_optional_clock_selected_at_j2000_s(
                    &sp3_handle,
                    c"G01".as_ptr(),
                    t,
                    t,
                    &mut got,
                )
            },
            SidereonStatus::Ok
        );
        assert_opt_clock_matches(got, expected_sp3);
        assert!(got.has_clock);

        // 2. SP3 without clock: position present, clock absent!
        let mut clockless_samples = sp3.precise_ephemeris_samples();
        for s in &mut clockless_samples {
            s.clock_s = None;
        }
        let clockless_interp = PreciseEphemerisInterpolant::from_samples(clockless_samples)
            .expect("clockless interpolant");
        let clockless_handle = SidereonPreciseEphemerisInterpolant {
            inner: clockless_interp.clone(),
        };
        let expected_clockless = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
            &clockless_interp,
            sat,
            t,
            t,
        )
        .expect("core clockless");
        assert!(expected_clockless.is_some());
        assert!(expected_clockless.unwrap().value.1.is_none());
        assert_eq!(
            unsafe {
                sidereon_precise_interpolant_position_optional_clock_selected_at_j2000_s(
                    &clockless_handle,
                    c"G01".as_ptr(),
                    t,
                    t,
                    &mut got,
                )
            },
            SidereonStatus::Ok
        );
        assert_opt_clock_matches(got, expected_clockless);
        assert!(got.has_state && !got.has_clock);

        // 3. MmapPreciseEphemerisInterpolant (artifact).
        let artifact_bytes = clockless_interp.to_mmap_store_bytes().expect("store bytes");
        let leaked: &'static [u8] = Box::leak(artifact_bytes.into_boxed_slice());
        let mmap_interp = MmapPreciseEphemerisInterpolant::from_bytes(leaked).expect("mmap");
        let expected_mmap = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
            &mmap_interp,
            sat,
            t,
            t,
        )
        .expect("core mmap");
        let artifact_handle = SidereonPreciseInterpolantArtifact { inner: mmap_interp };
        assert_eq!(
            unsafe {
                sidereon_precise_artifact_source_position_optional_clock_selected_at_j2000_s(
                    &artifact_handle,
                    c"G01".as_ptr(),
                    t,
                    t,
                    &mut got,
                )
            },
            SidereonStatus::Ok
        );
        assert_opt_clock_matches(got, expected_mmap);

        // 4. Broadcast, SBAS, SSR, and polymorphic RinexSppSource via SidereonEphemerisSourceRef.
        let nav_bytes = include_bytes!("../tests/fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx");
        let mut bcast_ptr: *mut SidereonBroadcastEphemeris = ptr::null_mut();
        assert_eq!(
            unsafe {
                crate::broadcast::sidereon_broadcast_ephemeris_parse_nav(
                    nav_bytes.as_ptr(),
                    nav_bytes.len(),
                    &mut bcast_ptr,
                )
            },
            SidereonStatus::Ok
        );
        let bcast = unsafe { &*bcast_ptr };
        let t_nav = 646_315_200.0;
        let expected_nav = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
            bcast.inner.as_ref(),
            sat,
            t_nav,
            t_nav,
        )
        .expect("core nav");
        assert_eq!(
            unsafe {
                sidereon_broadcast_position_optional_clock_selected_at_j2000_s(
                    bcast_ptr,
                    c"G01".as_ptr(),
                    t_nav,
                    t_nav,
                    &mut got,
                )
            },
            SidereonStatus::Ok
        );
        assert_opt_clock_matches(got, expected_nav);

        // SBAS store (empty, BroadcastFallback mode).
        let sbas_store = SidereonSbasCorrectionStore {
            inner: SbasCorrectionStore::new(),
        };
        let geo: GnssSatelliteId = "S20".parse().expect("S20");
        let sbas_src = SbasCorrectedEphemeris::new(bcast.inner.as_ref(), &sbas_store.inner, geo);
        let expected_sbas = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
            &sbas_src, sat, t_nav, t_nav,
        )
        .expect("core sbas");
        assert_eq!(
            unsafe {
                sidereon_sbas_position_optional_clock_selected_at_j2000_s(
                    bcast_ptr,
                    &sbas_store,
                    c"S20".as_ptr(),
                    0,
                    c"G01".as_ptr(),
                    t_nav,
                    t_nav,
                    &mut got,
                )
            },
            SidereonStatus::Ok
        );
        assert_opt_clock_matches(got, expected_sbas);

        // SSR store (empty, fallback to broadcast).
        let ssr_store = SidereonSsrCorrectionStore {
            inner: SsrCorrectionStore::default(),
        };
        let ssr_src = SsrCorrectedEphemeris::new(bcast.inner.as_ref(), &ssr_store.inner)
            .with_staleness(StalenessPolicy::seconds(60.0));
        let expected_ssr = EphemerisSource::try_position_optional_clock_selected_at_j2000_s(
            &ssr_src, sat, t_nav, t_nav,
        )
        .expect("core ssr");
        assert_eq!(
            unsafe {
                sidereon_ssr_position_optional_clock_selected_at_j2000_s(
                    bcast_ptr,
                    &ssr_store,
                    c"G01".as_ptr(),
                    t_nav,
                    t_nav,
                    60.0,
                    0,
                    false,
                    0,
                    0,
                    &mut got,
                )
            },
            SidereonStatus::Ok
        );
        assert_opt_clock_matches(got, expected_ssr);

        // Polymorphic SidereonEphemerisSourceRef with RinexSppSource::with_broadcast_context.
        let mut src_ref = MaybeUninit::<SidereonEphemerisSourceRef>::uninit();
        assert_eq!(
            unsafe { sidereon_ephemeris_source_ref_sp3(&sp3_handle, src_ref.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let mut src_ref = unsafe { src_ref.assume_init() };
        assert_eq!(
            unsafe {
                sidereon_ephemeris_source_ref_set_rinex_broadcast_context(&mut src_ref, bcast_ptr)
            },
            SidereonStatus::Ok
        );
        let wrapped = RinexSppSource::with_broadcast_context(&sp3, bcast.inner.as_ref());
        let expected_wrapped =
            EphemerisSource::try_position_optional_clock_selected_at_j2000_s(&wrapped, sat, t, t)
                .expect("core wrapped");
        assert_eq!(
            unsafe {
                sidereon_ephemeris_source_position_optional_clock_selected_at_j2000_s(
                    &src_ref,
                    c"G01".as_ptr(),
                    t,
                    t,
                    &mut got,
                )
            },
            SidereonStatus::Ok
        );
        assert_opt_clock_matches(got, expected_wrapped);

        unsafe {
            crate::broadcast::sidereon_broadcast_ephemeris_free(bcast_ptr);
        }
    }
}
