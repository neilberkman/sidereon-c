//! Polymorphic ephemeris source descriptor (`SidereonEphemerisSourceRef`) and
//! `EphemerisSource::try_position_optional_clock_selected_at_j2000_s` across
//! every ephemeris source exposed by this interface.

use super::*;
use crate::precise::precise_source_error_to_status;
use crate::sbas::{sbas_solve_mode_from_c, SidereonSbasCorrectionStore};
use crate::ssr::{ssr_fallback_from_c, ssr_size_policy_from_c, SidereonSsrCorrectionStore};
use sidereon_core::positioning::{EphemerisSource, RinexSppAssemblySource, RinexSppSource};
use sidereon_core::sbas::SbasCorrectedEphemeris;
use sidereon_core::ssr::SsrCorrectedEphemeris;
use sidereon_core::staleness::StalenessPolicy;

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
    SbasCorrected = 4,
    /// SSR-corrected broadcast ephemeris (`SidereonBroadcastEphemeris` + `SidereonSsrCorrectionStore`).
    SsrCorrected = 5,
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
        if source.abi_version != SIDEREON_EPHEMERIS_SOURCE_REF_ABI_VERSION {
            set_last_error(format!(
                "{OP}: unsupported SidereonEphemerisSourceRef abi_version {}",
                source.abi_version
            ));
            return SidereonStatus::InvalidArgument;
        }
        source.rinex_broadcast_context = broadcast;
        SidereonStatus::Ok
    })
}

pub(crate) unsafe fn validate_source_ref_version(
    fn_name: &str,
    source: &SidereonEphemerisSourceRef,
) -> Result<(), SidereonStatus> {
    if source.abi_version != SIDEREON_EPHEMERIS_SOURCE_REF_ABI_VERSION {
        set_last_error(format!(
            "{fn_name}: unsupported SidereonEphemerisSourceRef abi_version {}",
            source.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(())
}

/// Execute `f` with a `&dyn EphemerisSource` corresponding to `source`.
/// When `source.rinex_broadcast_context` is non-NULL, wraps the base source in
/// `RinexSppSource::with_broadcast_context`.
pub(crate) unsafe fn with_ephemeris_source<R>(
    fn_name: &str,
    source: *const SidereonEphemerisSourceRef,
    f: impl FnOnce(&dyn EphemerisSource) -> R,
) -> Result<R, SidereonStatus> {
    let source = require_ref(source, fn_name, "source")?;
    validate_source_ref_version(fn_name, source)?;
    let broadcast_ctx = if source.rinex_broadcast_context.is_null() {
        None
    } else {
        Some((*source.rinex_broadcast_context).inner.as_ref())
    };
    let invoke = |base: &dyn EphemerisSource| -> R {
        if let Some(ctx) = broadcast_ctx {
            let wrapped = RinexSppSource::with_broadcast_context(base, ctx);
            f(&wrapped)
        } else {
            f(base)
        }
    };
    match source.kind {
        k if k == SidereonEphemerisSourceKind::Sp3 as u32 => {
            let sp3 = require_ref(source.sp3, fn_name, "source.sp3")?;
            Ok(invoke(&sp3.inner))
        }
        k if k == SidereonEphemerisSourceKind::Broadcast as u32 => {
            let bcast = require_ref(source.broadcast, fn_name, "source.broadcast")?;
            Ok(invoke(bcast.inner.as_ref()))
        }
        k if k == SidereonEphemerisSourceKind::PreciseInterpolant as u32 => {
            let interp = require_ref(
                source.precise_interpolant,
                fn_name,
                "source.precise_interpolant",
            )?;
            Ok(invoke(&interp.inner))
        }
        k if k == SidereonEphemerisSourceKind::PreciseArtifact as u32 => {
            let artifact =
                require_ref(source.precise_artifact, fn_name, "source.precise_artifact")?;
            Ok(invoke(&artifact.inner))
        }
        k if k == SidereonEphemerisSourceKind::SbasCorrected as u32 => {
            let bcast = require_ref(source.broadcast, fn_name, "source.broadcast")?;
            let store = require_ref(source.sbas_store, fn_name, "source.sbas_store")?;
            let geo = parse_satellite_token(fn_name, source.sbas_geo_sat.bytes.as_ptr())?;
            let mode = sbas_solve_mode_from_c(fn_name, source.sbas_mode)?;
            let corrected = SbasCorrectedEphemeris::new(bcast.inner.as_ref(), &store.inner, geo)
                .with_mode(mode);
            Ok(invoke(&corrected))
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
            let corrected = SsrCorrectedEphemeris::new(bcast.inner.as_ref(), &store.inner)
                .with_staleness(StalenessPolicy::seconds(source.ssr_staleness_s))
                .with_fallback(fallback)
                .with_correction_size_policy(size_policy);
            Ok(invoke(&corrected))
        }
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonEphemerisSourceKind {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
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
    let source = require_ref(source, fn_name, "source")?;
    validate_source_ref_version(fn_name, source)?;
    if !source.rinex_broadcast_context.is_null() {
        set_last_error(format!(
            "{fn_name}: rinex_broadcast_context is not supported for observable ephemeris sources"
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    match source.kind {
        k if k == SidereonEphemerisSourceKind::Sp3 as u32 => {
            let sp3 = require_ref(source.sp3, fn_name, "source.sp3")?;
            Ok(visitor.visit(&sp3.inner))
        }
        k if k == SidereonEphemerisSourceKind::Broadcast as u32 => {
            let bcast = require_ref(source.broadcast, fn_name, "source.broadcast")?;
            Ok(visitor.visit(bcast.inner.as_ref()))
        }
        k if k == SidereonEphemerisSourceKind::PreciseInterpolant as u32 => {
            let interp = require_ref(
                source.precise_interpolant,
                fn_name,
                "source.precise_interpolant",
            )?;
            Ok(visitor.visit(&interp.inner))
        }
        k if k == SidereonEphemerisSourceKind::PreciseArtifact as u32 => {
            let artifact =
                require_ref(source.precise_artifact, fn_name, "source.precise_artifact")?;
            Ok(visitor.visit(&artifact.inner))
        }
        k if k == SidereonEphemerisSourceKind::SbasCorrected as u32 => {
            let bcast = require_ref(source.broadcast, fn_name, "source.broadcast")?;
            let store = require_ref(source.sbas_store, fn_name, "source.sbas_store")?;
            let geo = parse_satellite_token(fn_name, source.sbas_geo_sat.bytes.as_ptr())?;
            let mode = sbas_solve_mode_from_c(fn_name, source.sbas_mode)?;
            let corrected = SbasCorrectedEphemeris::new(bcast.inner.as_ref(), &store.inner, geo)
                .with_mode(mode);
            Ok(visitor.visit(&corrected))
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
            let corrected = SsrCorrectedEphemeris::new(bcast.inner.as_ref(), &store.inner)
                .with_staleness(StalenessPolicy::seconds(source.ssr_staleness_s))
                .with_fallback(fallback)
                .with_correction_size_policy(size_policy);
            Ok(visitor.visit(&corrected))
        }
        other => {
            set_last_error(format!(
                "{fn_name}: unknown SidereonEphemerisSourceKind {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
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
    let source_ref = require_ref(source, fn_name, "source")?;
    validate_source_ref_version(fn_name, source_ref)?;
    if source_ref.rinex_broadcast_context.is_null() {
        if source_ref.kind == SidereonEphemerisSourceKind::Broadcast as u32 {
            let bcast = require_ref(source_ref.broadcast, fn_name, "source.broadcast")?;
            return Ok(visitor.visit(bcast.inner.as_ref()));
        }
        if source_ref.kind == SidereonEphemerisSourceKind::Sp3 as u32 {
            let sp3 = require_ref(source_ref.sp3, fn_name, "source.sp3")?;
            return Ok(visitor.visit(&sp3.inner));
        }
    }
    let broadcast_ctx = if source_ref.rinex_broadcast_context.is_null() {
        None
    } else {
        Some((*source_ref.rinex_broadcast_context).inner.as_ref())
    };
    let mut base_ref = *source_ref;
    base_ref.rinex_broadcast_context = ptr::null();
    with_ephemeris_source(fn_name, &base_ref, |base| match broadcast_ctx {
        Some(ctx) => {
            let wrapped = RinexSppSource::with_broadcast_context(base, ctx);
            visitor.visit(&wrapped)
        }
        None => {
            let wrapped = RinexSppSource::new(base);
            visitor.visit(&wrapped)
        }
    })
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
            Err(status) => status,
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
        let sp3_handle = SidereonSp3 { inner: sp3.clone() };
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
