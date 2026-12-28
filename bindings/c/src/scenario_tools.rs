//! Scenarios over any ephemeris source, their check without a simulation, the digests they
//! declare, and simulated observations as input of a solve and as a RINEX file.

use super::*;
use crate::engine_error::engine_error_operation_boundary;
use crate::ephemeris_source::{
    with_observable_ephemeris_source, ObservableSourceVisitor, SidereonEphemerisSourceKind,
    SidereonEphemerisSourceRef,
};
use crate::geometry_source::write_list;
use crate::ionex::SidereonIonex;
use crate::rinex::{SidereonRinexObs, SidereonRinexObsPseudorange};
use crate::scenario::{
    init_scenario_output, map_scenario_error, scenario_from_json, scenario_ionex_identity,
    write_scenario_simulation, SidereonScenarioSimulation,
};
use sidereon_core::ephemeris::EphemerisSource;
use sidereon_core::observables::ObservableEphemerisSource;
use sidereon_core::scenario::{
    ionex_content_fingerprint, scenario_source_transcript_fingerprint_with_limit,
    simulate_scenario_with_media_and_limit, simulate_scenario_with_source_media_and_limit,
    DeclaredIonexSource, DeclaredScenarioSource, Scenario, ScenarioConstellation, ScenarioError,
    ScenarioExternalProduct, ScenarioExternalProductKind, ScenarioMediaSources,
    SyntheticObservationSet, DEFAULT_MAX_SCENARIO_EPOCHS,
};

/// The limit of epochs: 0 states that of the engine.
fn epoch_limit(max_epochs: u64) -> u64 {
    if max_epochs == 0 {
        DEFAULT_MAX_SCENARIO_EPOCHS
    } else {
        max_epochs
    }
}

/// The product that the constellation of the scenario declares, which has to be of the kind
/// of the source. Functions of the caller stand for any kind.
unsafe fn declared_product(
    op: &str,
    scenario: &Scenario,
    source: *const SidereonEphemerisSourceRef,
) -> Result<ScenarioExternalProduct, SidereonStatus> {
    use SidereonEphemerisSourceKind as Kind;
    let ScenarioConstellation::ExternalProducts {
        source: declared, ..
    } = &scenario.constellation
    else {
        return Err(extra_invalid_arg(
            op,
            "the constellation of the scenario takes no source",
        ));
    };
    let kind = require_ref(source, op, "source")?.kind;
    let precise = [Kind::Sp3, Kind::PreciseInterpolant, Kind::PreciseArtifact];
    let broadcast = [Kind::Broadcast, Kind::SbasCorrected, Kind::SsrCorrected];
    let is_one_of = |kinds: &[Kind]| kinds.iter().any(|&known| known as u32 == kind);
    let fits = match declared.kind {
        ScenarioExternalProductKind::Sp3 => !is_one_of(&broadcast),
        ScenarioExternalProductKind::Broadcast => !is_one_of(&precise),
        _ => !is_one_of(&precise) && !is_one_of(&broadcast),
    };
    if fits {
        Ok(declared.clone())
    } else {
        Err(extra_invalid_arg(
            op,
            format!(
                "the scenario declares a source of kind {:?}, not one of kind {kind}",
                declared.kind
            ),
        ))
    }
}

/// Run `body` with the media products of the scenario: an IONEX product, or none for NULL.
unsafe fn with_media<T>(
    op: &str,
    scenario: &Scenario,
    ionex: *const SidereonIonex,
    body: impl FnOnce(&ScenarioMediaSources<'_>) -> Result<T, SidereonStatus>,
) -> Result<T, SidereonStatus> {
    let Some(ionex) = ionex.as_ref() else {
        return body(&ScenarioMediaSources::default());
    };
    let identity = scenario_ionex_identity(op, scenario)?;
    body(&ScenarioMediaSources {
        ionex: Some(DeclaredIonexSource::new(&ionex.inner, &identity)),
    })
}

struct Simulate<'a> {
    scenario: &'a Scenario,
    identity: ScenarioExternalProduct,
    media: &'a ScenarioMediaSources<'a>,
    max_epochs: u64,
}

impl ObservableSourceVisitor<Result<SyntheticObservationSet, ScenarioError>> for Simulate<'_> {
    fn visit<S>(self, source: &S) -> Result<SyntheticObservationSet, ScenarioError>
    where
        S: EphemerisSource + ObservableEphemerisSource,
    {
        simulate_scenario_with_source_media_and_limit(
            self.scenario,
            &DeclaredScenarioSource::new(source, self.identity),
            self.media,
            self.max_epochs,
        )
    }
}

struct Fingerprint<'a>(Simulate<'a>);

impl ObservableSourceVisitor<Result<String, ScenarioError>> for Fingerprint<'_> {
    fn visit<S>(self, source: &S) -> Result<String, ScenarioError>
    where
        S: EphemerisSource + ObservableEphemerisSource,
    {
        scenario_source_transcript_fingerprint_with_limit(
            self.0.scenario,
            &DeclaredScenarioSource::new(source, self.0.identity),
            self.0.media,
            self.0.max_epochs,
        )
    }
}

/// Simulate a scenario from JSON text over any ephemeris source.
///
/// The scenario declares its product: kind sp3 takes an SP3 product or an interpolant of
/// one, broadcast takes broadcast ephemerides with or without corrections, and a source of
/// functions stands for any kind, tle too. The content_digest in the scenario has to be the
/// one of sidereon_scenario_source_fingerprint for the same source. A NULL source is for a
/// scenario with Keplerian satellites of its own. ionex is NULL or the product that the
/// ionosphere model of the scenario declares. max_epochs limits the epochs; 0 is the limit
/// of the engine.
///
/// Safety: data points to len readable bytes of UTF-8; source is NULL or a live reference;
/// ionex is NULL or live; out_simulation points to handle storage. Release the handle with
/// sidereon_scenario_simulation_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_scenario_simulate_json_with_source(
    data: *const u8,
    len: usize,
    source: *const SidereonEphemerisSourceRef,
    ionex: *const SidereonIonex,
    max_epochs: u64,
    out_simulation: *mut *mut SidereonScenarioSimulation,
) -> SidereonStatus {
    const OP: &str = "sidereon_scenario_simulate_json_with_source";
    clear_outputs!([out_simulation], [data => len, source, ionex], [crate::source_ranges(source)]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_scenario_output(OP, out_simulation));
        let scenario = c_try!(scenario_from_json(OP, data, len));
        let max_epochs = epoch_limit(max_epochs);
        let set = c_try!(with_media(OP, &scenario, ionex, |media| {
            if source.is_null() {
                simulate_scenario_with_media_and_limit(&scenario, media, max_epochs)
            } else {
                let identity = declared_product(OP, &scenario, source)?;
                with_observable_ephemeris_source(
                    OP,
                    source,
                    Simulate {
                        scenario: &scenario,
                        identity,
                        media,
                        max_epochs,
                    },
                )?
            }
            .map_err(|error| map_scenario_error(OP, error))
        }));
        c_try!(write_scenario_simulation(OP, out_simulation, set));
        SidereonStatus::Ok
    })
}

/// Compute the digest of an ephemeris source that a scenario declares as content_digest:
/// it covers the states that the simulation reads. The content_digest in the JSON text may
/// be any text that is not empty here. The other arguments are those of
/// sidereon_scenario_simulate_json_with_source. The text has no NUL. Output uses the
/// variable-length contract documented in the header.
///
/// Safety: data points to data_len readable bytes of UTF-8; source is a live reference;
/// ionex is NULL or live; out points to len bytes or is NULL when len is 0; out_written and
/// out_required are writable.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_scenario_source_fingerprint(
    data: *const u8,
    data_len: usize,
    source: *const SidereonEphemerisSourceRef,
    ionex: *const SidereonIonex,
    max_epochs: u64,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_scenario_source_fingerprint";
    clear_outputs!(
        [out_written, out_required; out => len],
        [data => data_len, source, ionex],
        [crate::source_ranges(source)]
    );
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let scenario = c_try!(scenario_from_json(OP, data, data_len));
        let identity = c_try!(declared_product(OP, &scenario, source));
        let digest = c_try!(with_media(OP, &scenario, ionex, |media| {
            let simulate = Simulate {
                scenario: &scenario,
                identity,
                media,
                max_epochs: epoch_limit(max_epochs),
            };
            with_observable_ephemeris_source(OP, source, Fingerprint(simulate))?
                .map_err(|error| map_scenario_error(OP, error))
        }));
        write_list(OP, digest.as_bytes(), out, len, out_written, out_required)
    })
}

/// Compute the digest of an IONEX product that a scenario declares as content_digest. The
/// text has no NUL. Output uses the variable-length contract documented in the header.
///
/// Safety: ionex is live; out points to len bytes or is NULL when len is 0; out_written and
/// out_required are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ionex_content_fingerprint(
    ionex: *const SidereonIonex,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ionex_content_fingerprint";
    clear_outputs!([out_written, out_required; out => len], [ionex]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let ionex = c_try!(require_ref(ionex, OP, "ionex"));
        let digest =
            c_try!(ionex_content_fingerprint(&ionex.inner)
                .map_err(|error| map_scenario_error(OP, error)));
        write_list(OP, digest.as_bytes(), out, len, out_written, out_required)
    })
}

/// Check a scenario from JSON text without a simulation. The digest of a declared product
/// is not checked: that takes the product.
///
/// Safety: data points to len readable bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn sidereon_scenario_validate_json(
    data: *const u8,
    len: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_scenario_validate_json";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let scenario = c_try!(scenario_from_json(OP, data, len));
        match scenario.validate() {
            Ok(()) => SidereonStatus::Ok,
            Err(error) => map_scenario_error(OP, error),
        }
    })
}

/// List the epochs of a scenario, seconds since J2000. max_epochs is as in
/// sidereon_scenario_simulate_json_with_source. Output uses the variable-length contract
/// documented in the header.
///
/// Safety: data points to data_len readable bytes of UTF-8; out points to len doubles or is
/// NULL when len is 0; out_written and out_required are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_scenario_epochs_from_json(
    data: *const u8,
    data_len: usize,
    max_epochs: u64,
    out: *mut f64,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_scenario_epochs_from_json";
    clear_outputs!([out_written, out_required; out => len], [data => data_len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let scenario = c_try!(scenario_from_json(OP, data, data_len));
        let epochs = c_try!(scenario
            .epochs
            .try_epochs_j2000_s(epoch_limit(max_epochs))
            .map_err(|error| map_scenario_error(OP, error)));
        write_list(OP, &epochs, out, len, out_written, out_required)
    })
}

/// List the satellites of a scenario. Output uses the variable-length contract documented
/// in the header.
///
/// Safety: data points to data_len readable bytes of UTF-8; out points to len tokens or is
/// NULL when len is 0; out_written and out_required are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_scenario_satellites_from_json(
    data: *const u8,
    data_len: usize,
    out: *mut SidereonSatelliteToken,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_scenario_satellites_from_json";
    clear_outputs!([out_written, out_required; out => len], [data => data_len]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let scenario = c_try!(scenario_from_json(OP, data, data_len));
        let satellites: Vec<_> = scenario
            .satellites()
            .into_iter()
            .map(satellite_token)
            .collect();
        write_list(OP, &satellites, out, len, out_written, out_required)
    })
}

/// List the pseudoranges of one simulated epoch for a position solve, one for each
/// satellite: the first signal of the scenario for its system. Output uses the
/// variable-length contract documented in the header.
///
/// Safety: simulation is live; out points to len rows or is NULL when len is 0; out_written
/// and out_required are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_scenario_epoch_pseudoranges(
    simulation: *const SidereonScenarioSimulation,
    epoch_index: usize,
    out: *mut SidereonRinexObsPseudorange,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_scenario_epoch_pseudoranges";
    clear_outputs!([out_written, out_required; out => len], [simulation]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let set = &c_try!(require_ref(simulation, OP, "simulation")).inner;
        let epochs = set.receiver_truth.len();
        if epoch_index >= epochs {
            return extra_invalid_arg(OP, format!("epoch_index {epoch_index} of {epochs} epochs"));
        }
        let rows: Vec<_> = set
            .spp_observations_for_epoch(epoch_index)
            .iter()
            .map(|row| SidereonRinexObsPseudorange {
                sat_id: satellite_token(row.satellite_id),
                pseudorange_m: row.pseudorange_m,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// Make a RINEX observation file of simulated observations. sidereon_rinex_obs_to_rinex_text
/// writes its text. The observations, the epochs and the position of the receiver in the
/// header, which is that of the first epoch, are rounded to the digits of the file: 0.1 mm
/// for the position. sidereon_scenario_receiver_truth has it in full. The interval in the
/// header is absent for a cadence that is no whole number of milliseconds or that is wider
/// than the record.
///
/// Safety: simulation is live; out_obs points to handle storage. Release the handle with
/// sidereon_rinex_obs_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_scenario_to_rinex_obs(
    simulation: *const SidereonScenarioSimulation,
    out_obs: *mut *mut SidereonRinexObs,
) -> SidereonStatus {
    const OP: &str = "sidereon_scenario_to_rinex_obs";
    clear_outputs!([out_obs], [simulation]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_obs, OP, "out_obs"));
        let simulation = c_try!(require_ref(simulation, OP, "simulation"));
        let inner = simulation.inner.to_rinex_observation_file();
        write_boxed_handle(out, SidereonRinexObs { inner });
        SidereonStatus::Ok
    })
}
