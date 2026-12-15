//! precise_samples_smoke.c: sidereon-core's precise-ephemeris samples of the
//! GRG SP3, the batch range predictions from the SP3 and from a source rebuilt
//! from those samples, the refusals of an empty and a single-sample set, the
//! clocks next to a sample without a clock, and the state of a source whose
//! first clock overflows in microseconds.

#[path = "../w6_shared.rs"]
mod shared;

use shared::*;
use sidereon_core::astro::time::TimeScale;
use sidereon_core::ephemeris::{
    PreciseEphemerisInterpolant, PreciseEphemerisSample, PreciseEphemerisSamples, Sp3,
};
use sidereon_core::observables::{
    predict_ranges, ObservableEphemerisSource, ObservableStateElementStatus, PredictOptions,
    RangePrediction, RangePredictionRequest,
};
use sidereon_core::GnssSatelliteId;
use valgen::{read_bytes, tests_path};

fn predictions(
    name: &str,
    source: &dyn ObservableEphemerisSource,
    requests: &[RangePredictionRequest],
) {
    let mut out = vec![
        RangePrediction {
            geometric_range_m: 0.0,
            sat_clock_s: None,
            transmit_time_j2000_s: 0.0,
            sat_pos_ecef_m: [0.0; 3],
        };
        requests.len()
    ];
    predict_ranges(source, requests, PredictOptions::default(), &mut out).expect("predict");
    def_bits_array(
        &format!("{name}_RANGE_BITS"),
        &out.iter().map(|p| p.geometric_range_m).collect::<Vec<_>>(),
    );
    def_bits_array(
        &format!("{name}_TRANSMIT_BITS"),
        &out.iter()
            .map(|p| p.transmit_time_j2000_s)
            .collect::<Vec<_>>(),
    );
    println!(
        "static const bool {name}_HAS_CLOCK[{}] = {{ {} }};",
        out.len(),
        out.iter()
            .map(|p| p.sat_clock_s.is_some().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    def_bits_array(
        &format!("{name}_CLOCK_BITS"),
        &out.iter()
            .map(|p| p.sat_clock_s.unwrap_or(0.0))
            .collect::<Vec<_>>(),
    );
    def_bits_array(
        &format!("{name}_SAT_POS_BITS"),
        &out.iter()
            .flat_map(|p| p.sat_pos_ecef_m)
            .collect::<Vec<_>>(),
    );
}

fn main() {
    let guard = "SIDEREON_W6_PRECISE_SAMPLES_PINS_H";
    valgen::header_start("w6_precise_samples", guard);
    let sp3 = Sp3::parse(&read_bytes(&tests_path(
        "fixtures/sp3/GRG0MGXFIN_20201760000_01D_15M_ORB.SP3",
    )))
    .expect("GRG SP3");
    let samples = sp3.precise_ephemeris_samples();
    comment("Sample count and the interior sample the test predicts around.");
    def_size("W6_PS_SAMPLE_COUNT", samples.len());
    let mid = samples.len() / 2;
    let t0 = sample_j2000_s(&samples[mid]);
    def_str("W6_PS_MID_SAT", &samples[mid].sat.to_string());
    def_bits("W6_PS_MID_EPOCH_BITS", t0);
    let receiver = [4027894.0, 307046.0, 4919474.0];
    let requests: Vec<RangePredictionRequest> = [t0 - 300.0, t0, t0 + 300.0]
        .into_iter()
        .map(|t| RangePredictionRequest::new(samples[mid].sat, receiver, t))
        .collect();
    comment("Range predictions from the SP3.");
    predictions("W6_PS_SP3", &sp3, &requests);
    let rebuilt =
        PreciseEphemerisSamples::from_samples(samples_through_c(&samples)).expect("samples source");
    comment("Range predictions from the source rebuilt from the copied-out samples.");
    predictions("W6_PS_SAMPLES", &rebuilt, &requests);

    comment("from_samples refuses empty and one-record inputs.");
    def_bool(
        "W6_PS_EMPTY_REFUSED",
        PreciseEphemerisSamples::from_samples(Vec::new()).is_err(),
    );
    let mut lone = samples_through_c(&samples[mid..=mid])[0];
    lone.clock_event = false;
    def_bool(
        "W6_PS_LONE_REFUSED",
        PreciseEphemerisSamples::from_samples(vec![lone]).is_err(),
    );

    // Twelve G01 samples 900 s apart, as the smoke program builds them, with
    // the clock each index gives.
    let g01: GnssSatelliteId = "G01".parse().expect("G01");
    let series = |clock: &dyn Fn(i32) -> Option<f64>| -> Vec<PreciseEphemerisSample> {
        (0..12)
            .map(|i| PreciseEphemerisSample {
                sat: g01,
                epoch: instant_through_c(TimeScale::Gpst, 900.0 * f64::from(i)),
                position_ecef_m: [
                    20_200_000.0 + 1000.0 * f64::from(i),
                    14_000_000.0,
                    21_000_000.0,
                ],
                clock_s: clock(i),
                clock_event: false,
            })
            .collect()
    };

    // The sample at 5400 s has no clock: between it and the next sample, at
    // the next sample's exact epoch, and one microsecond after it.
    let missing = PreciseEphemerisSamples::from_samples(series(&|i| (i != 6).then_some(5.0e-6)))
        .expect("samples source with a missing clock");
    let epochs = [5850.0, 6300.0, 6300.0 + 1.0e-6];
    let states: Vec<_> = epochs
        .iter()
        .map(|&epoch| {
            let batch = missing.observable_states_at_shared_j2000_s(&[g01], epoch);
            assert_eq!(
                batch.element_status(0),
                Some(ObservableStateElementStatus::Valid),
                "state at {epoch} s"
            );
            batch.clocks_s[0]
        })
        .collect();
    comment("Clocks next to the sample without a clock (5400 s): 5850 s, 6300 s, 6300 s + 1 us.");
    def_size("W6_PS_MISSING_CLOCK_QUERY_COUNT", states.len());
    println!(
        "static const bool W6_PS_MISSING_CLOCK_HAS_CLOCK[{}] = {{ {} }};",
        states.len(),
        states
            .iter()
            .map(|clock| clock.is_some().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    def_bits_array(
        "W6_PS_MISSING_CLOCK_CLOCK_BITS",
        &states
            .iter()
            .map(|clock| clock.unwrap_or(0.0))
            .collect::<Vec<_>>(),
    );

    // The first clock is DBL_MAX, whose value in microseconds exceeds the
    // binary64 range.
    let overflow = series(&|i| Some(if i == 0 { f64::MAX } else { 5.0e-6 }));
    let source = PreciseEphemerisSamples::from_samples(overflow.clone())
        .expect("samples source with a microsecond-overflow clock");
    let interpolant = PreciseEphemerisInterpolant::from_samples(overflow)
        .expect("interpolant with a microsecond-overflow clock");
    let batch = source.observable_states_at_shared_j2000_s(&[g01], 900.0);
    assert_eq!(
        batch,
        interpolant.observable_states_at_shared_j2000_s(&[g01], 900.0),
        "samples source and interpolant agree"
    );
    comment("from_samples accepts a DBL_MAX clock: G01 at the second sample epoch (900 s).");
    def(
        "W6_PS_US_OVERFLOW_ELEMENT_STATUS",
        c_enum(
            "SIDEREON_OBSERVABLE_STATE_ELEMENT_STATUS",
            &batch
                .element_status(0)
                .unwrap_or(ObservableStateElementStatus::Error),
        ),
    );
    def_bits_array(
        "W6_PS_US_OVERFLOW_POSITION_BITS",
        &batch.positions_ecef_m[0],
    );
    def_bool("W6_PS_US_OVERFLOW_HAS_CLOCK", batch.clocks_s[0].is_some());
    def_bits(
        "W6_PS_US_OVERFLOW_CLOCK_BITS",
        batch.clocks_s[0].unwrap_or(0.0),
    );
    valgen::header_end(guard);
}
