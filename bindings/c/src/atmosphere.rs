use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, record_engine_error, SidereonEngineErrorFamily,
};

// ===========================================================================

/// Number of entries in an NRLMSISE-00 Ap-history array (matches the core
/// `ApArray` length).
pub const SIDEREON_ATMOSPHERE_AP_ARRAY_LEN: usize = 7;

/// Inputs to the NRLMSISE-00 neutral-atmosphere evaluation (Picone et al.,
/// 2002; Hedin, 1987).
///
/// Domain limits: `doy` in `1..=366`, `alt_km` in `[0, 1000]` km, `lat_deg` in
/// `[-90, 90]` degrees, and `f107`, `f107a`, `ap`, and every element of
/// `ap_array` (when `has_ap_array` is true) finite and nonnegative.
///
/// When `has_lst` is false the core derives local apparent solar time from `sec`
/// and `lon_deg`; when true, `lst` (hours) is used verbatim. When `has_ap_array`
/// is false the scalar `ap` drives the daily magnetic forcing (`switches[9] = 1`);
/// when true, `ap_array` supplies the 7-element 3-hour `Ap` history and
/// `sidereon_atmosphere_nrlmsise00` evaluates `gtd7d` in Ap-history mode
/// (`switches[9] = -1`). `f107`, `f107a` and `ap` have to be stated;
/// `sidereon_atmosphere_reference_indices` gives those of a quiet Sun.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAtmosphereInput {
    /// Calendar year.
    pub year: i32,
    /// Day of year, 1..=366 (values outside this range return `out_of_domain`
    /// with `field = "doy"`).
    pub doy: i32,
    /// Seconds into the UTC day.
    pub sec: f64,
    /// Geodetic altitude, kilometers (valid in `[0, 1000]`).
    pub alt_km: f64,
    /// Geodetic latitude, degrees (valid in `[-90, 90]`; values outside return
    /// `out_of_domain` with `field = "g_lat"`).
    pub lat_deg: f64,
    /// Geodetic longitude, degrees.
    pub lon_deg: f64,
    /// Whether `lst` carries a caller-supplied local solar time. When false the
    /// core derives it from `sec` and `lon_deg`.
    pub has_lst: bool,
    /// Local apparent solar time, hours. Used only when has_lst is true.
    pub lst: f64,
    /// Daily F10.7 solar flux (finite and nonnegative).
    pub f107: f64,
    /// 81-day average F10.7 solar flux (finite and nonnegative).
    pub f107a: f64,
    /// Daily magnetic index Ap (finite and nonnegative). Used when has_ap_array is false.
    pub ap: f64,
    /// Whether `ap_array` carries a 7-element 3-hour Ap history (selects Ap-history mode).
    pub has_ap_array: bool,
    /// 7-element 3-hour Ap history (finite and nonnegative), used only when has_ap_array is true.
    pub ap_array: [f64; SIDEREON_ATMOSPHERE_AP_ARRAY_LEN],
}

/// An NRLMSISE-00 input with has_lst and has_ap_array cleared, and the epoch and
/// location fields zeroed for the caller to fill (`doy` must be set to `1..=366`
/// before calling `sidereon_atmosphere_nrlmsise00`). `f107`, `f107a` and `ap` are NaN:
/// the density depends on them by factors, so a value left out is refused as not
/// finite. `sidereon_atmosphere_reference_indices` gives values for a quiet Sun.
#[no_mangle]
pub extern "C" fn sidereon_atmosphere_input_default() -> SidereonAtmosphereInput {
    SidereonAtmosphereInput {
        year: 0,
        doy: 0,
        sec: 0.0,
        alt_km: 0.0,
        lat_deg: 0.0,
        lon_deg: 0.0,
        has_lst: false,
        lst: 0.0,
        f107: f64::NAN,
        f107a: f64::NAN,
        ap: f64::NAN,
        has_ap_array: false,
        ap_array: [0.0; SIDEREON_ATMOSPHERE_AP_ARRAY_LEN],
    }
}

/// NRLMSISE-00 output.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonAtmosphereOutput {
    /// Total mass density, kilograms per cubic meter.
    pub density_kg_m3: f64,
    /// Temperature at the requested altitude, kelvin.
    pub temperature_k: f64,
}

/// Evaluate NRLMSISE-00 total mass density and temperature at a geodetic point
/// and epoch (Picone et al., 2002; Hedin, 1987). Evaluates
/// `sidereon_core::astro::atmosphere::gtd7d` with metric flags, deriving local
/// solar time via `local_solar_time(sec, lon_deg)` when `has_lst` is false (or
/// using `lst` verbatim when true). When `has_ap_array` is true, switch 9 is
/// set to `-1` so `ap_array` drives 3-hour Ap-history forcing; otherwise
/// switch 9 stays `1` and scalar `ap` drives daily forcing.
///
/// Domain limits: `doy` in `1..=366`, `alt_km` in `[0, 1000]` km, `lat_deg` in
/// `[-90, 90]` degrees, and `f107`, `f107a`, `ap`, and `ap_array` entries (when
/// `has_ap_array` is true) finite and nonnegative. Violations, non-finite inputs,
/// and evaluations with a result that is not finite return
/// `SIDEREON_STATUS_INVALID_ARGUMENT` with
/// `SIDEREON_ENGINE_ERROR_FAMILY_ATMOSPHERE` (`out_of_domain` or
/// `non_finite_input`). The `missing_ap_array` variant also belongs to the
/// `SIDEREON_ENGINE_ERROR_FAMILY_ATMOSPHERE` error schema for completeness, but
/// is not triggerable through `sidereon_atmosphere_nrlmsise00` because
/// `has_ap_array` always pairs Ap-history mode selection with `ap_array`.
///
/// Every finite result of the model is returned, a negative density included.
///
/// Safety: input must point to a SidereonAtmosphereInput; out must point to a
/// SidereonAtmosphereOutput.
#[no_mangle]
pub unsafe extern "C" fn sidereon_atmosphere_nrlmsise00(
    input: *const SidereonAtmosphereInput,
    out: *mut SidereonAtmosphereOutput,
) -> SidereonStatus {
    clear_outputs!([out], [input]);
    engine_error_operation_boundary(
        "sidereon_atmosphere_nrlmsise00",
        SidereonStatus::Panic,
        || {
            let out = c_try!(require_out(out, "sidereon_atmosphere_nrlmsise00", "out"));
            let input = c_try!(require_ref(
                input,
                "sidereon_atmosphere_nrlmsise00",
                "input"
            ));
            let output = match gtd7d(&atmosphere_input_from_c(input), &default_switches(input)) {
                Ok(output) => output,
                Err(err) => return map_atmosphere_error("sidereon_atmosphere_nrlmsise00", err),
            };
            *out = SidereonAtmosphereOutput {
                density_kg_m3: output.density(),
                temperature_k: output.temperature_alt(),
            };
            SidereonStatus::Ok
        },
    )
}

/// Local apparent solar time in hours, from 0 to below 24, that NRLMSISE-00 takes when none
/// is stated: sec / 3600 + lon_deg / 15.
///
/// Safety: out_hours is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_atmosphere_local_solar_time(
    sec: f64,
    lon_deg: f64,
    out_hours: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_atmosphere_local_solar_time";
    clear_outputs!([out_hours], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_hours, OP, "out_hours"));
        for (value, name) in [(sec, "sec"), (lon_deg, "lon_deg")] {
            if !value.is_finite() {
                return map_atmosphere_error(OP, AtmosphereError::NonFiniteInput(name));
            }
        }
        *out = local_solar_time(sec, lon_deg);
        SidereonStatus::Ok
    })
}

/// Number of switches of NRLMSISE-00, with the one for the units.
pub const SIDEREON_ATMOSPHERE_SWITCH_COUNT: usize = 24;

/// Options of sidereon_atmosphere_nrlmsise00_detailed. Fill it with
/// sidereon_atmosphere_options_init: a struct filled with zeros turns all variations off.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonAtmosphereOptions {
    /// Switches of the model. The first is 1 for metres and kilograms and 0 for centimetres
    /// and grams. The others turn a variation off with 0 and on with 1; 2 keeps only its
    /// cross terms. In their order: F10.7, time independent, symmetrical annual,
    /// symmetrical semiannual, asymmetrical annual, asymmetrical semiannual, diurnal,
    /// semidiurnal, daily Ap, all UT and longitude effects, longitudinal, UT and mixed UT
    /// with longitude, mixed Ap with UT and longitude, terdiurnal, departures from
    /// diffusive equilibrium, and the temperatures and densities TINF, TLB, TN1, S, TN2,
    /// NLB, TN3 and the turbopause. The ninth is -1 for the Ap history of the input.
    pub switches: [i32; SIDEREON_ATMOSPHERE_SWITCH_COUNT],
    /// Whether the total mass density contains the anomalous oxygen, which counts for the
    /// drag above 500 km.
    pub anomalous_oxygen_in_total: bool,
}

/// All values of NRLMSISE-00. Densities are per cubic metre and in kilograms per cubic
/// metre, or per cubic centimetre and in grams per cubic centimetre with the first switch 0.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonAtmosphereComposition {
    /// Number density of helium.
    pub helium: f64,
    /// Number density of atomic oxygen.
    pub oxygen: f64,
    /// Number density of molecular nitrogen.
    pub nitrogen_molecules: f64,
    /// Number density of molecular oxygen.
    pub oxygen_molecules: f64,
    /// Number density of argon.
    pub argon: f64,
    /// Number density of hydrogen.
    pub hydrogen: f64,
    /// Number density of atomic nitrogen.
    pub nitrogen: f64,
    /// Number density of anomalous oxygen.
    pub anomalous_oxygen: f64,
    /// Total mass density.
    pub mass_density: f64,
    /// Temperature of the exosphere, kelvin.
    pub exospheric_temperature_k: f64,
    /// Temperature at the altitude, kelvin.
    pub temperature_k: f64,
}

/// Fill *out with the options of sidereon_atmosphere_nrlmsise00: metres and kilograms, all
/// variations on and the anomalous oxygen in the total. Set the ninth switch, at index 9,
/// to -1 for an input with has_ap_array.
///
/// Safety: out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_atmosphere_options_init(
    out: *mut SidereonAtmosphereOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_atmosphere_options_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out")).write(SidereonAtmosphereOptions {
            switches: Flags::metric().switches,
            anomalous_oxygen_in_total: true,
        });
        SidereonStatus::Ok
    })
}

fn atmosphere_switches(
    op: &str,
    options: &SidereonAtmosphereOptions,
    has_ap_array: bool,
) -> Result<Flags, SidereonStatus> {
    for (index, &switch) in options.switches.iter().enumerate() {
        let known = match index {
            0 => (0..=1).contains(&switch),
            9 => (-1..=2).contains(&switch),
            _ => (0..=2).contains(&switch),
        };
        if !known {
            return Err(extra_invalid_arg(
                op,
                format!("switch {index} has the unknown value {switch}"),
            ));
        }
    }
    if has_ap_array && options.switches[9] != -1 {
        return Err(extra_invalid_arg(
            op,
            "ap_array is read only with switch 9 at -1",
        ));
    }
    Ok(Flags::new(options.switches))
}

/// Evaluate NRLMSISE-00 as sidereon_atmosphere_nrlmsise00 and give the density of each
/// species and the temperature of the exosphere too, with own switches of the model. NULL
/// options are those of sidereon_atmosphere_nrlmsise00, for either kind of Ap. With options
/// the ninth switch and has_ap_array have to agree.
///
/// Safety: input points to a SidereonAtmosphereInput; options is NULL or points to a
/// SidereonAtmosphereOptions; out points to a SidereonAtmosphereComposition.
#[no_mangle]
pub unsafe extern "C" fn sidereon_atmosphere_nrlmsise00_detailed(
    input: *const SidereonAtmosphereInput,
    options: *const SidereonAtmosphereOptions,
    out: *mut SidereonAtmosphereComposition,
) -> SidereonStatus {
    const OP: &str = "sidereon_atmosphere_nrlmsise00_detailed";
    clear_outputs!([out], [input, options]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out, OP, "out"));
        let input = c_try!(require_ref(input, OP, "input"));
        let (flags, in_total) = match options.as_ref() {
            None => (default_switches(input), true),
            Some(options) => (
                c_try!(atmosphere_switches(OP, options, input.has_ap_array)),
                options.anomalous_oxygen_in_total,
            ),
        };
        let input = atmosphere_input_from_c(input);
        let found = if in_total {
            gtd7d(&input, &flags)
        } else {
            gtd7(&input, &flags)
        };
        let found = c_try!(found.map_err(|error| map_atmosphere_error(OP, error)));
        let [helium, oxygen, nitrogen_molecules, oxygen_molecules, argon, mass_density, hydrogen, nitrogen, anomalous_oxygen] =
            found.d;
        *out = SidereonAtmosphereComposition {
            helium,
            oxygen,
            nitrogen_molecules,
            oxygen_molecules,
            argon,
            hydrogen,
            nitrogen,
            anomalous_oxygen,
            mass_density,
            exospheric_temperature_k: found.temperature_exo(),
            temperature_k: found.temperature_alt(),
        };
        SidereonStatus::Ok
    })
}

fn atmosphere_input_from_c(input: &SidereonAtmosphereInput) -> NrlmsiseInput {
    NrlmsiseInput {
        year: input.year,
        doy: input.doy,
        sec: input.sec,
        alt: input.alt_km,
        g_lat: input.lat_deg,
        g_long: input.lon_deg,
        lst: if input.has_lst {
            input.lst
        } else {
            local_solar_time(input.sec, input.lon_deg)
        },
        f107a: input.f107a,
        f107: input.f107,
        ap: input.ap,
        ap_array: input.has_ap_array.then_some(input.ap_array),
    }
}

/// All variations on, in metres and kilograms; the Ap history drives the model if there is
/// one.
fn default_switches(input: &SidereonAtmosphereInput) -> Flags {
    let mut switches = Flags::metric().switches;
    if input.has_ap_array {
        switches[9] = -1;
    }
    Flags::new(switches)
}

// ============================================================================
// Capability-parity additions: thin extern-C wrappers over existing core fns.
// Every function here marshals C input into the engine type, calls the cited
// sidereon-core entry point, and copies the result back. No modeling lives here.

fn atmosphere_node(kind: &str, fields: serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "kind": kind,
        "fields": fields,
    })
}

/// Convert an `AtmosphereError` into a structured JSON error node.
pub(crate) fn atmosphere_error_value(error: &AtmosphereError) -> serde_json::Value {
    use AtmosphereError as E;
    match error {
        E::MissingApArray => atmosphere_node("missing_ap_array", serde_json::json!({})),
        E::NonFiniteInput(field) => atmosphere_node(
            "non_finite_input",
            serde_json::json!({
                "field": *field,
            }),
        ),
        E::OutOfDomain(field) => atmosphere_node(
            "out_of_domain",
            serde_json::json!({
                "field": *field,
            }),
        ),
    }
}

fn map_atmosphere_error(fn_name: &str, err: AtmosphereError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Atmosphere,
        fn_name,
        atmosphere_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    SidereonStatus::InvalidArgument
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        clear_engine_error, sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
        SidereonEngineErrorFamily, SidereonEngineErrorInfo,
    };
    use crate::SidereonStatus;
    use serde_json::Value;
    use std::ptr;

    fn quiet_sun_input() -> SidereonAtmosphereInput {
        SidereonAtmosphereInput {
            f107: DEFAULT_F107,
            f107a: DEFAULT_F107A,
            ap: DEFAULT_AP,
            ..sidereon_atmosphere_input_default()
        }
    }

    #[test]
    fn table_driven_atmosphere_error_mapping() {
        use sidereon_core::astro::atmosphere::AtmosphereError as E;

        // 1. MissingApArray
        let err = E::MissingApArray;
        let val = atmosphere_error_value(&err);
        assert_eq!(val["kind"], "missing_ap_array");
        assert_eq!(val["fields"], serde_json::json!({}));

        // 2. NonFiniteInput named fields
        for field in [
            "alt", "g_lat", "g_long", "sec", "lst", "f107", "f107a", "ap", "ap_array",
        ] {
            let err = E::NonFiniteInput(field);
            let val = atmosphere_error_value(&err);
            assert_eq!(val["kind"], "non_finite_input");
            assert_eq!(val["fields"]["field"], field);
        }

        // 3. OutOfDomain named fields
        for field in [
            "doy",
            "alt",
            "g_lat",
            "f107",
            "f107a",
            "ap",
            "ap_array",
            "model output",
        ] {
            let err = E::OutOfDomain(field);
            let val = atmosphere_error_value(&err);
            assert_eq!(val["kind"], "out_of_domain");
            assert_eq!(val["fields"]["field"], field);
        }
    }

    #[test]
    fn atmosphere_public_producer_control_and_refusals() {
        clear_engine_error();

        unsafe {
            // Seed real existing domain refusal immediately before valid success control
            let mut bad_input = quiet_sun_input();
            bad_input.year = 2024;
            bad_input.doy = 100;
            bad_input.sec = 3600.0;
            bad_input.alt_km = -10.0;

            let mut out = SidereonAtmosphereOutput {
                density_kg_m3: 0.0,
                temperature_k: 0.0,
            };
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&bad_input, &mut out),
                SidereonStatus::InvalidArgument
            );

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Atmosphere);
            assert!(info.payload_len > 0);

            // Valid success control clears TLS error
            let mut input = quiet_sun_input();
            input.year = 2024;
            input.doy = 100;
            input.sec = 3600.0;
            input.alt_km = 400.0;
            input.lat_deg = 30.0;
            input.lon_deg = -90.0;

            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&input, &mut out),
                SidereonStatus::Ok
            );
            assert!(out.density_kg_m3 > 0.0);
            assert!(out.temperature_k > 0.0);

            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);

            // Non-producing reader retains clean state
            let _def = sidereon_atmosphere_input_default();
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);
        }

        // Real public refusal 1: out-of-domain altitude (-10 km)
        unsafe {
            let mut input = quiet_sun_input();
            input.year = 2024;
            input.doy = 100;
            input.sec = 3600.0;
            input.alt_km = -10.0;

            let mut out = SidereonAtmosphereOutput {
                density_kg_m3: 0.0,
                temperature_k: 0.0,
            };
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&input, &mut out),
                SidereonStatus::InvalidArgument
            );

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Atmosphere);
            assert!(info.payload_len > 0);

            let mut written = 0;
            let mut required = 0;
            let mut buf = vec![0u8; info.payload_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, info.payload_len);
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "atmosphere");
            assert_eq!(payload["operation"], "sidereon_atmosphere_nrlmsise00");
            assert_eq!(payload["error"]["kind"], "out_of_domain");
            assert_eq!(payload["error"]["fields"]["field"], "alt");
        }

        // Real public refusal 2: non-finite input altitude (NaN)
        unsafe {
            let mut input = quiet_sun_input();
            input.year = 2024;
            input.doy = 100;
            input.sec = 3600.0;
            input.alt_km = f64::NAN;

            let mut out = SidereonAtmosphereOutput {
                density_kg_m3: 0.0,
                temperature_k: 0.0,
            };
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&input, &mut out),
                SidereonStatus::InvalidArgument
            );

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Atmosphere);
            assert!(info.payload_len > 0);

            let mut written = 0;
            let mut required = 0;
            let mut buf = vec![0u8; info.payload_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, info.payload_len);
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "atmosphere");
            assert_eq!(payload["operation"], "sidereon_atmosphere_nrlmsise00");
            assert_eq!(payload["error"]["kind"], "non_finite_input");
            assert_eq!(payload["error"]["fields"]["field"], "alt");
        }
    }

    #[test]
    fn atmosphere_producer_early_clearing_and_retention() {
        clear_engine_error();

        unsafe {
            // Seed error via real refusal
            let mut input = quiet_sun_input();
            input.year = 2024;
            input.doy = 100;
            input.sec = 3600.0;
            input.alt_km = -10.0;

            let mut out = SidereonAtmosphereOutput {
                density_kg_m3: 0.0,
                temperature_k: 0.0,
            };
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&input, &mut out),
                SidereonStatus::InvalidArgument
            );

            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Atmosphere);
            let expected_len = info.payload_len;
            assert!(expected_len > 0);

            // Non-producing call retains error: sidereon_atmosphere_input_default
            let _def = sidereon_atmosphere_input_default();
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Atmosphere);
            assert_eq!(info.payload_len, expected_len);

            // Two-pass payload retrieval: Pass 1 query length
            let mut written = 999;
            let mut required = 0;
            assert_eq!(
                sidereon_last_engine_error_payload(ptr::null_mut(), 0, &mut written, &mut required),
                SidereonStatus::Ok
            );
            assert_eq!(written, 0);
            assert_eq!(required, expected_len);

            // Short buffer query returns InvalidArgument and retains
            let mut short_buf = vec![0u8; expected_len - 1];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    short_buf.as_mut_ptr(),
                    short_buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(written, 0);
            assert_eq!(required, expected_len);

            // Pass 2: Exact buffer query succeeds
            let mut buf = vec![0u8; expected_len];
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            assert_eq!(written, expected_len);
            assert_eq!(required, expected_len);

            // Slot still retains
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Atmosphere);

            // Producer early argument failure (null pointer) clears slot before checks!
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(ptr::null(), &mut out),
                SidereonStatus::NullPointer
            );
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::None);
            assert_eq!(info.payload_len, 0);
        }
    }

    #[test]
    fn atmosphere_refuses_out_of_domain_doy_latitude_and_negative_ap_array() {
        clear_engine_error();

        let assert_out_of_domain = |expected_field: &str| unsafe {
            let mut info = SidereonEngineErrorInfo {
                family: SidereonEngineErrorFamily::None,
                payload_len: 0,
            };
            assert_eq!(
                sidereon_last_engine_error_info(&mut info),
                SidereonStatus::Ok
            );
            assert_eq!(info.family, SidereonEngineErrorFamily::Atmosphere);
            let mut buf = vec![0u8; info.payload_len];
            let (mut written, mut required) = (0, 0);
            assert_eq!(
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                ),
                SidereonStatus::Ok
            );
            let payload: Value = serde_json::from_slice(&buf).expect("valid JSON");
            assert_eq!(payload["schema_version"], 1);
            assert_eq!(payload["family"], "atmosphere");
            assert_eq!(payload["operation"], "sidereon_atmosphere_nrlmsise00");
            assert_eq!(payload["error"]["kind"], "out_of_domain");
            assert_eq!(payload["error"]["fields"]["field"], expected_field);
        };

        let mut base = quiet_sun_input();
        base.year = 2024;
        base.doy = 100;
        base.sec = 3600.0;
        base.alt_km = 400.0;
        base.lat_deg = 30.0;
        base.lon_deg = -90.0;

        let mut out = SidereonAtmosphereOutput {
            density_kg_m3: 0.0,
            temperature_k: 0.0,
        };

        unsafe {
            // Day of year outside 1..=366 is refused.
            for bad_doy in [-1, 0, 367] {
                let mut input = base;
                input.doy = bad_doy;
                assert_eq!(
                    sidereon_atmosphere_nrlmsise00(&input, &mut out),
                    SidereonStatus::InvalidArgument
                );
                assert_out_of_domain("doy");
            }

            // Latitude outside -90..=90 deg is refused.
            for bad_lat in [-90.001, 90.001] {
                let mut input = base;
                input.lat_deg = bad_lat;
                assert_eq!(
                    sidereon_atmosphere_nrlmsise00(&input, &mut out),
                    SidereonStatus::InvalidArgument
                );
                assert_out_of_domain("g_lat");
            }

            // Negative Ap-history element is refused.
            let mut neg_ap = base;
            neg_ap.has_ap_array = true;
            neg_ap.ap_array = [4.0, 4.0, -1.0, 4.0, 4.0, 4.0, 4.0];
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&neg_ap, &mut out),
                SidereonStatus::InvalidArgument
            );
            assert_out_of_domain("ap_array");

            // Inclusive domain endpoints (doy 1 and 366, lat -90 and +90) succeed.
            for (doy, lat) in [(1, -90.0), (366, 90.0)] {
                let mut input = base;
                input.doy = doy;
                input.lat_deg = lat;
                assert_eq!(
                    sidereon_atmosphere_nrlmsise00(&input, &mut out),
                    SidereonStatus::Ok
                );
                assert!(out.density_kg_m3 > 0.0);
                assert!(out.temperature_k > 0.0);
            }
        }
    }

    #[test]
    fn atmosphere_returns_every_finite_result() {
        let mut input = quiet_sun_input();
        input.year = 2024;
        input.doy = 172;
        input.sec = 29000.0;
        input.lat_deg = 60.0;
        input.lon_deg = -70.0;
        input.has_lst = true;
        input.lst = 16.0;

        let (mut returned, mut refused) = (0, 0);
        for alt_km in [0.0, 30.0, 50.0, 62.0, 80.0, 100.0, 200.0, 400.0] {
            for ap in [400.0, 600.0, 700.0, 1000.0, 5000.0] {
                input.alt_km = alt_km;
                input.ap = ap;
                let core = NrlmsiseInput {
                    year: input.year,
                    doy: input.doy,
                    sec: input.sec,
                    alt: alt_km,
                    g_lat: input.lat_deg,
                    g_long: input.lon_deg,
                    lst: input.lst,
                    f107a: input.f107a,
                    f107: input.f107,
                    ap,
                    ap_array: None,
                };
                let mut out = SidereonAtmosphereOutput {
                    density_kg_m3: 0.0,
                    temperature_k: 0.0,
                };
                let status = unsafe { sidereon_atmosphere_nrlmsise00(&input, &mut out) };
                let label = format!("alt {alt_km} km, ap {ap}");
                let Ok(expected) = gtd7d(&core, &Flags::metric()) else {
                    assert_eq!(status, SidereonStatus::InvalidArgument, "{label}");
                    refused += 1;
                    continue;
                };
                assert_eq!(status, SidereonStatus::Ok, "{label}");
                assert_eq!(out.density_kg_m3.to_bits(), expected.density().to_bits());
                assert_eq!(
                    out.temperature_k.to_bits(),
                    expected.temperature_alt().to_bits()
                );
                returned += 1;
            }
        }
        assert_eq!((returned, refused), (37, 3));
    }

    #[test]
    fn atmosphere_ap_history_matches_engine_gtd7d_and_differs_from_scalar_ap() {
        clear_engine_error();

        let mut quiet = quiet_sun_input();
        quiet.year = 2020;
        quiet.doy = 175;
        quiet.sec = 43200.0;
        quiet.alt_km = 400.0;
        quiet.lat_deg = 55.0;
        quiet.lon_deg = 12.0;

        let storm_array = [100.0, 80.0, 90.0, 110.0, 70.0, 60.0, 50.0];
        let mut storm = quiet;
        storm.has_ap_array = true;
        storm.ap_array = storm_array;

        let mut storm_modified = storm;
        storm_modified.ap_array[6] = 200.0;

        let mut storm_explicit_lst = storm;
        storm_explicit_lst.has_lst = true;
        storm_explicit_lst.lst = 14.25;

        let mut quiet_out = SidereonAtmosphereOutput {
            density_kg_m3: 0.0,
            temperature_k: 0.0,
        };
        let mut storm_out = quiet_out;
        let mut storm_modified_out = quiet_out;
        let mut storm_lst_out = quiet_out;

        unsafe {
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&quiet, &mut quiet_out),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&storm, &mut storm_out),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&storm_modified, &mut storm_modified_out),
                SidereonStatus::Ok
            );
            assert_eq!(
                sidereon_atmosphere_nrlmsise00(&storm_explicit_lst, &mut storm_lst_out),
                SidereonStatus::Ok
            );
        }

        // Scalar ap path matches Flags::metric() bit for bit.
        let derived_lst = local_solar_time(quiet.sec, quiet.lon_deg);
        let core_quiet = NrlmsiseInput {
            year: quiet.year,
            doy: quiet.doy,
            sec: quiet.sec,
            alt: quiet.alt_km,
            g_lat: quiet.lat_deg,
            g_long: quiet.lon_deg,
            lst: derived_lst,
            f107a: quiet.f107a,
            f107: quiet.f107,
            ap: quiet.ap,
            ap_array: None,
        };
        let expected_quiet = gtd7d(&core_quiet, &Flags::metric()).expect("quiet");
        assert_eq!(
            quiet_out.density_kg_m3.to_bits(),
            expected_quiet.density().to_bits()
        );
        assert_eq!(
            quiet_out.temperature_k.to_bits(),
            expected_quiet.temperature_alt().to_bits()
        );

        // Ap-history path matches gtd7d with switches[9] = -1 bit for bit.
        let mut ap_switches = [1; 24];
        ap_switches[9] = -1;
        let ap_flags = Flags::new(ap_switches);

        let mut core_storm = core_quiet;
        core_storm.ap_array = Some(storm_array);
        let expected_storm = gtd7d(&core_storm, &ap_flags).expect("storm");
        assert_eq!(
            storm_out.density_kg_m3.to_bits(),
            expected_storm.density().to_bits()
        );
        assert_eq!(
            storm_out.temperature_k.to_bits(),
            expected_storm.temperature_alt().to_bits()
        );

        // Storm Ap history must actually alter both density and temperature relative to quiet ap.
        assert_ne!(
            storm_out.density_kg_m3.to_bits(),
            quiet_out.density_kg_m3.to_bits()
        );
        assert_ne!(
            storm_out.temperature_k.to_bits(),
            quiet_out.temperature_k.to_bits()
        );
        assert!(storm_out.density_kg_m3 > quiet_out.density_kg_m3);

        // Changing a trailing 3-hour history entry changes the result and matches gtd7d.
        let mut core_storm_modified = core_storm;
        core_storm_modified.ap_array = Some(storm_modified.ap_array);
        let expected_modified = gtd7d(&core_storm_modified, &ap_flags).expect("modified storm");
        assert_eq!(
            storm_modified_out.density_kg_m3.to_bits(),
            expected_modified.density().to_bits()
        );
        assert_eq!(
            storm_modified_out.temperature_k.to_bits(),
            expected_modified.temperature_alt().to_bits()
        );
        assert_ne!(
            storm_modified_out.density_kg_m3.to_bits(),
            storm_out.density_kg_m3.to_bits()
        );

        // Explicit LST combines cleanly with Ap-history mode.
        let mut core_storm_lst = core_storm;
        core_storm_lst.lst = storm_explicit_lst.lst;
        let expected_storm_lst = gtd7d(&core_storm_lst, &ap_flags).expect("storm explicit lst");
        assert_eq!(
            storm_lst_out.density_kg_m3.to_bits(),
            expected_storm_lst.density().to_bits()
        );
        assert_eq!(
            storm_lst_out.temperature_k.to_bits(),
            expected_storm_lst.temperature_alt().to_bits()
        );
    }
}
