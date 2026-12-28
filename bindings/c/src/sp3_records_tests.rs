//! The parts of precise products against the engine, on a product with velocity
//! records, a clock without a position and a satellite that is not known.

use super::*;
use crate::precise::*;
use crate::precise_artifact::*;
use crate::rinex_clock::SidereonClockEpoch;
use crate::sp3::*;
use crate::sp3_records::*;
use sidereon_core::ephemeris::{
    assess_continuity, compare_position_series, sp3_ecef_state_to_eci, ContinuityOptions,
    ReferenceState,
};
use std::ffi::CString;
use std::mem::MaybeUninit;

fn text(path: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(root.join(path)).unwrap()
}

/// An IGS orbit with a velocity record after every position, no position of G03 in
/// the fourth epoch, and one record of a satellite that is not known.
fn velocity_text() -> String {
    let source = text("tests/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3");
    let mut out = String::new();
    let mut epoch = 0;
    for line in source.replacen("#cP", "#cV", 1).lines() {
        if line.starts_with('*') {
            epoch += 1;
        }
        if line == "EOF" {
            out.push_str("PX77      1.000000      2.000000      3.000000      4.000000\n");
        }
        let Some(record) = line.strip_prefix('P') else {
            out.push_str(line);
            out.push('\n');
            continue;
        };
        let satellite = &record[..3];
        if epoch == 4 && satellite == "G03" {
            out.push_str(&format!(
                "PG03{:14.6}{:14.6}{:14.6}{}\n",
                0.0,
                0.0,
                0.0,
                &record[45..59]
            ));
        } else {
            out.push_str(line);
            out.push('\n');
        }
        out.push_str(&format!(
            "V{satellite}{:14.6}{:14.6}{:14.6}{:14.6}\n",
            21_000.5, -1_500.25, 7_300.125, 0.5
        ));
    }
    out
}

fn loaded(text: &str) -> SidereonSp3 {
    SidereonSp3::new(Sp3::parse_str(text).unwrap())
}

unsafe fn rows<T: Copy>(
    read: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> Vec<T> {
    let (mut written, mut required) = (usize::MAX, usize::MAX);
    assert_eq!(
        read(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok
    );
    assert_eq!(written, 0);
    let mut out: Vec<T> = Vec::with_capacity(required);
    assert_eq!(
        read(out.as_mut_ptr(), required, &mut written, &mut required),
        SidereonStatus::Ok
    );
    assert_eq!(written, required);
    out.set_len(written);
    out
}

fn token(satellite: &SidereonSatelliteToken) -> String {
    unsafe { CStr::from_ptr(satellite.bytes.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn last_error() -> String {
    crate::source_positioning_tests::last_message()
}

fn same_epoch(epoch: &SidereonClockEpoch, expected: &Instant) -> bool {
    crate::rinex_clock::clock_epoch_from_c("test", "epoch", epoch).ok() == Some(*expected)
}

fn samples_of(sp3: &SidereonSp3) -> Vec<SidereonPreciseEphemerisSampleV2> {
    unsafe {
        rows(|out, len, written, required| {
            sidereon_sp3_precise_ephemeris_samples_v2(sp3, out, len, written, required)
        })
    }
}

#[test]
fn the_header_has_every_field_of_the_file() {
    let sp3 = loaded(&velocity_text());
    let expected = &sp3.inner.header;
    let mut header = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_sp3_header(&sp3, header.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let header = header.assume_init();
        assert_eq!(header.version, SidereonSp3Version::C as u32);
        assert_eq!(header.data_type, SidereonSp3DataType::Velocity as u32);
        assert_eq!(header.num_epochs, expected.num_epochs);
        assert_eq!(header.gnss_week, 2416);
        assert_eq!(header.seconds_of_week, 345_600.0);
        assert_eq!(header.epoch_interval_s, 900.0);
        assert_eq!((header.mjd, header.mjd_fraction), (61160, 0.0));
        assert_eq!(header.time_scale, time_scale_to_c_code(TimeScale::Gpst));
        assert!(header.has_pos_vel_base && header.has_clock_rate_base);
        assert_eq!((header.pos_vel_base, header.clock_rate_base), (1.25, 1.025));

        use SidereonSp3HeaderText as Text;
        for (field, value) in [
            (Text::DataUsed, Some("ORBIT")),
            (Text::CoordinateSystem, Some("IGc20")),
            (Text::OrbitType, Some("HLM")),
            (Text::Agency, Some("IGS")),
            (Text::FileType, Some("G")),
            (Text::TimeSystem, Some("GPS")),
        ] {
            let present = std::cell::Cell::new(false);
            let bytes = rows(|out, len, written, required| {
                sidereon_sp3_header_text(
                    &sp3,
                    field as u32,
                    present.as_ptr(),
                    out,
                    len,
                    written,
                    required,
                )
            });
            assert_eq!(String::from_utf8(bytes).unwrap(), value.unwrap_or(""));
            assert_eq!(present.get(), value.is_some(), "{field:?}");
        }
        let (mut present, mut written, mut required) = (true, 1, 1);
        let mut short = [7; 2];
        assert_eq!(
            sidereon_sp3_header_text(
                &sp3,
                Text::Agency as u32,
                &mut present,
                short.as_mut_ptr(),
                2,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((present, short, written, required), (false, [7; 2], 0, 3));
        present = true;
        assert_eq!(
            sidereon_sp3_header_text(
                &sp3,
                6,
                &mut present,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(!present && last_error().contains("SidereonSp3HeaderText"));

        let satellites = rows(|out, len, written, required| {
            sidereon_sp3_header_satellites(&sp3, out, len, written, required)
        });
        assert_eq!(satellites.len(), expected.satellites.len());
        for (index, row) in satellites.iter().enumerate() {
            assert_eq!(
                token(&row.satellite),
                expected.satellites[index].to_string()
            );
            assert!(row.has_accuracy_code);
            assert_eq!(row.accuracy_code, expected.satellite_accuracy_codes[index]);
        }

        let mut count = 0;
        assert_eq!(
            sidereon_sp3_comment_count(&sp3, &mut count),
            SidereonStatus::Ok
        );
        assert_eq!(count, 4);
        let comment = rows(|out, len, written, required| {
            sidereon_sp3_comment(&sp3, 3, out, len, written, required)
        });
        assert_eq!(comment, sp3.inner.comments[3].as_bytes());
        assert_eq!(
            sidereon_sp3_comment(&sp3, 4, ptr::null_mut(), 0, &mut written, &mut required),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_sp3_skipped_records(&sp3, &mut count),
            SidereonStatus::Ok
        );
        assert_eq!((count, sp3.inner.skipped_records), (1, 1));
    }
}

#[test]
fn a_clock_without_a_position_is_read_from_its_own_record() {
    let sp3 = loaded(&velocity_text());
    let satellite = CString::new("G03").unwrap();
    let mut record = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_sp3_clock_record(&sp3, satellite.as_ptr(), 3, record.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let record: SidereonSp3ClockRecord = record.assume_init();
        let id = parse_satellite_token("test", satellite.as_ptr()).unwrap();
        let expected = sp3.inner.clock_record(id, 3).unwrap();
        assert_eq!(record.clock_s, expected.clock_s);
        assert_eq!(record.clock_us, expected.clock_us);
        assert!((record.clock_s - record.clock_us * 1e-6).abs() < 1e-18);
        assert!(record.has_velocity_m_s && record.has_clock_rate_s_s && record.has_clock_rate_raw);
        assert_eq!(record.velocity_m_s, expected.velocity.unwrap().as_array());
        assert_eq!(record.clock_rate_s_s, expected.clock_rate_s_s.unwrap());
        assert_eq!(record.clock_rate_raw, 0.5);

        let all = rows(|out, len, written, required| {
            sidereon_sp3_clock_records_at(&sp3, 3, out, len, written, required)
        });
        assert_eq!(all.len(), 1);
        assert_eq!(token(&all[0].satellite), "G03");
        assert_eq!(all[0].clock_s, record.clock_s);
        let none = rows(|out, len, written, required| {
            sidereon_sp3_clock_records_at(&sp3, 2, out, len, written, required)
        });
        assert!(none.is_empty());

        let mut refused = MaybeUninit::uninit();
        for epoch in [2, 99] {
            assert_ne!(
                sidereon_sp3_clock_record(&sp3, satellite.as_ptr(), epoch, refused.as_mut_ptr()),
                SidereonStatus::Ok
            );
        }
        let (mut written, mut required) = (1, 1);
        assert_ne!(
            sidereon_sp3_clock_records_at(
                &sp3,
                99,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
    }
}

#[test]
fn samples_with_velocity_and_for_positioning_are_those_of_the_engine() {
    let sp3 = loaded(&velocity_text());
    let expected = sp3.inner.precise_ephemeris_state_samples();
    assert!(!expected.is_empty());
    unsafe {
        let states = rows(|out, len, written, required| {
            sidereon_sp3_state_samples(&sp3, out, len, written, required)
        });
        assert_eq!(states.len(), expected.len());
        for (row, sample) in states.iter().zip(&expected) {
            assert_eq!(token(&row.sat), sample.sat.to_string());
            assert_eq!(
                Some(row.epoch_j2000_s),
                instant_to_j2000_seconds(&sample.epoch)
            );
            assert_eq!(row.position_ecef_m, sample.position_ecef_m);
            assert_eq!(row.velocity_ecef_m_s, sample.velocity_ecef_m_s);
            assert_eq!(row.has_clock_s.then_some(row.clock_s), sample.clock_s);
            assert_eq!(
                row.has_clock_rate_s_s.then_some(row.clock_rate_s_s),
                sample.clock_rate_s_s
            );
        }

        let accuracies = rows(|out, len, written, required| {
            sidereon_sp3_positioning_accuracy_samples(&sp3, out, len, written, required)
        });
        let expected = sp3.inner.precise_ephemeris_positioning_accuracy_samples();
        assert_eq!(accuracies.len(), expected.len());
        let samples = samples_of(&sp3);
        assert_eq!(samples.len(), accuracies.len());
        for ((row, sample), position) in accuracies.iter().zip(&expected).zip(&samples) {
            assert_eq!(token(&row.sat), sample.sat.to_string());
            assert_eq!(token(&row.sat), token(&position.sat));
            assert!(same_epoch(&row.epoch, &sample.epoch));
            assert!(same_epoch(&position.epoch, &sample.epoch));
            let value = sp3_accuracy_value_to_c(sample.position_variance_m2[1]);
            assert_eq!(row.position_variance_m2[1].kind, value.kind);
            assert_eq!(
                row.position_variance_m2[1].value.to_bits(),
                value.value.to_bits()
            );
        }

        let position_only = loaded(&text(
            "tests/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3",
        ));
        let none = rows(|out, len, written, required| {
            sidereon_sp3_state_samples(&position_only, out, len, written, required)
        });
        assert!(none.is_empty());
    }
}

#[test]
fn an_earth_fixed_state_becomes_the_inertial_state_of_the_engine() {
    let sp3 = loaded(&velocity_text());
    unsafe {
        let states = rows(|out, len, written, required| {
            sidereon_sp3_state_samples(&sp3, out, len, written, required)
        });
        let mut time_scales = MaybeUninit::uninit();
        assert_eq!(
            crate::time::sidereon_timescales_from_utc(
                2026,
                4,
                30,
                9,
                44,
                42.0,
                time_scales.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let sample = crate::orbit_fit::SidereonOrientedPreciseEphemerisStateSample {
            sample: states[0],
            time_scales: time_scales.assume_init(),
            polar_motion_rad: [1e-6, 2e-6],
            permissive_orientation_ut1: true,
        };
        let core = crate::orbit_fit::oriented_state_samples_from_c("test", &sample, 1).unwrap();
        let expected = sp3_ecef_state_to_eci(&core[0].sample, &core[0].orientation).unwrap();
        let mut state = MaybeUninit::uninit();
        assert_eq!(
            sidereon_sp3_ecef_state_to_eci(&sample, state.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let state = state.assume_init();
        assert_eq!(state.epoch_s, expected.epoch_tdb_seconds);
        assert_eq!(state.position_km, expected.position_array());
        assert_eq!(state.velocity_km_s, expected.velocity_array());

        let mut refused = sample;
        refused.sample.velocity_ecef_m_s[2] = f64::NAN;
        let mut state = MaybeUninit::<SidereonCartesianState>::uninit();
        assert_eq!(
            sidereon_sp3_ecef_state_to_eci(&refused, state.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert!(last_error().contains("velocity_ecef_m_s"));
    }
}

#[test]
fn sources_are_sampled_and_compared_with_a_reference_series() {
    let sp3 = loaded(&text(
        "tests/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3",
    ));
    let g01 = CString::new("G01").unwrap();
    let g13 = CString::new("G13").unwrap();
    let epochs = sp3.inner.epochs_j2000_seconds();
    unsafe {
        let mut source = MaybeUninit::uninit();
        assert_eq!(
            crate::ephemeris_source::sidereon_ephemeris_source_ref_sp3(&sp3, source.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let source = source.assume_init();

        let satellites = [g01.as_ptr(), g13.as_ptr()];
        let epochs = &epochs;
        let source = &source;
        let satellites = &satellites;
        let sampled = |max_rows| {
            move |out, len, written, required| {
                sidereon_ephemeris_sample_with_source(
                    source,
                    satellites.as_ptr(),
                    satellites.len(),
                    epochs[5],
                    epochs[6],
                    300.0,
                    max_rows,
                    out,
                    len,
                    written,
                    required,
                )
            }
        };
        let by_source = rows(sampled(0));
        let by_product = rows(|out, len, written, required| {
            sidereon_sp3_ephemeris_sample(
                &sp3,
                satellites.as_ptr(),
                satellites.len(),
                sp3.inner.epochs_j2000_seconds()[5],
                sp3.inner.epochs_j2000_seconds()[6],
                300.0,
                out,
                len,
                written,
                required,
            )
        });
        assert_eq!((by_source.len(), by_product.len()), (8, 8));
        for (a, b) in by_source.iter().zip(&by_product) {
            assert_eq!(token(&a.sat_id), token(&b.sat_id));
            assert_eq!(a.epoch_j2000_s, b.epoch_j2000_s);
            assert_eq!(a.status, b.status);
            assert_eq!(a.position_ecef_m, b.position_ecef_m);
            assert_eq!(a.clock_s, b.clock_s);
        }
        assert!(by_source
            .iter()
            .any(|row| row.status == SidereonEphemerisSampleStatus::Gap));
        assert_eq!(rows(sampled(8)).len(), 8);
        let (mut written, mut required) = (1, 1);
        assert_ne!(
            sampled(7)(ptr::null_mut(), 0, &mut written, &mut required),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_ephemeris_sample_with_source(
                source,
                satellites.as_ptr(),
                0,
                epochs_first(&sp3),
                epochs_first(&sp3),
                300.0,
                0,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(last_error().contains("satellites must not be empty"));

        let reference: Vec<SidereonReferenceState> = by_source[..4]
            .iter()
            .enumerate()
            .map(|(index, row)| SidereonReferenceState {
                query_j2000_s: row.epoch_j2000_s,
                position_ecef_m: [
                    row.position_ecef_m[0] - 3.0 * index as f64,
                    row.position_ecef_m[1],
                    row.position_ecef_m[2] + 4.0 * index as f64,
                ],
                has_clock_s: index != 2,
                clock_s: row.clock_s + 1e-9,
            })
            .collect();
        let core: Vec<ReferenceState> = reference
            .iter()
            .map(|state| ReferenceState {
                query_j2000_s: state.query_j2000_s,
                position_ecef_m: state.position_ecef_m,
                clock_s: state.has_clock_s.then_some(state.clock_s),
            })
            .collect();
        let satellite = parse_satellite_token("test", g01.as_ptr()).unwrap();
        let expected = compare_position_series(&sp3.inner, satellite, &core).unwrap();
        let mut summary = MaybeUninit::<SidereonInterpolationComparison>::uninit();
        let summary_out = summary.as_mut_ptr();
        let differences = rows(|out, len, written, required| {
            sidereon_compare_position_series_with_source(
                source,
                g01.as_ptr(),
                reference.as_ptr(),
                reference.len(),
                summary_out,
                out,
                len,
                written,
                required,
            )
        });
        let summary = summary.assume_init();
        assert_eq!(summary.max_position_norm_m, expected.max_position_norm_m);
        assert!((summary.max_position_norm_m - 15.0).abs() < 1e-6);
        assert_eq!(summary.rms_position_norm_m, expected.rms_position_norm_m);
        assert_eq!(
            Some(summary.max_abs_clock_diff_s),
            expected.max_abs_clock_diff_s
        );
        assert_eq!(differences.len(), 4);
        for (row, core) in differences.iter().zip(&expected.per_epoch) {
            assert_eq!(row.position_diff_m, core.position_diff_m);
            assert_eq!(row.position_norm_m, core.position_norm_m);
            assert_eq!(row.interpolated_position_m, core.interpolated_position_m);
            assert_eq!(
                row.has_clock_diff_s.then_some(row.clock_diff_s),
                core.clock_diff_s
            );
        }
        assert!(!differences[2].has_reference_clock_s && !differences[2].has_clock_diff_s);
        let mut row = MaybeUninit::uninit();
        assert_eq!(
            sidereon_compare_position_series_with_source(
                source,
                g01.as_ptr(),
                reference.as_ptr(),
                reference.len(),
                summary_out,
                row.as_mut_ptr(),
                1,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert_eq!((written, required), (0, 4));
        assert_eq!((*summary_out).max_position_norm_m, 0.0);
        assert_eq!((*summary_out).rms_position_norm_m, 0.0);

        for (count, t) in [(0, reference[0].query_j2000_s), (1, 0.0)] {
            let state = SidereonReferenceState {
                query_j2000_s: t,
                ..reference[0]
            };
            assert_ne!(
                sidereon_compare_position_series_with_source(
                    source,
                    g01.as_ptr(),
                    &state,
                    count,
                    summary_out,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required
                ),
                SidereonStatus::Ok
            );
        }
    }
}

/// An epoch after the last record is compared only where the product extrapolates.
#[test]
fn a_series_past_the_records_needs_extrapolation() {
    let mut sp3 = loaded(&text(
        "tests/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3",
    ));
    let last = *sp3.inner.epochs_j2000_seconds().last().unwrap();
    let state = SidereonReferenceState {
        query_j2000_s: last + 1.0,
        position_ecef_m: [2.0e7, 1.0e7, 1.0e7],
        has_clock_s: false,
        clock_s: 0.0,
    };
    let compare = |sp3: &SidereonSp3| unsafe {
        let source = crate::source_positioning_tests::sp3_reference(sp3);
        let (mut written, mut required) = (0, 0);
        let mut summary = MaybeUninit::uninit();
        let status = sidereon_compare_position_series_with_source(
            &source,
            c"G01".as_ptr(),
            &state,
            1,
            summary.as_mut_ptr(),
            ptr::null_mut(),
            0,
            &mut written,
            &mut required,
        );
        (status, required)
    };
    assert_eq!(compare(&sp3), (SidereonStatus::Solve, 0));
    assert!(last_error().contains("epoch"), "{}", last_error());
    unsafe {
        assert_eq!(
            crate::extrapolation::sidereon_sp3_set_extrapolation(&mut sp3, true),
            SidereonStatus::Ok
        );
    }
    assert_eq!(compare(&sp3), (SidereonStatus::Ok, 1));
}

fn epochs_first(sp3: &SidereonSp3) -> f64 {
    sp3.inner.epochs_j2000_seconds()[0]
}

#[test]
fn samples_outside_a_product_are_checked_for_continuity() {
    let sp3 = loaded(&text(
        "tests/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3",
    ));
    let mut samples = samples_of(&sp3);
    let mut options = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_sp3_continuity_options_for_orbit_class(
                SidereonSp3OrbitClass::MeoGnss as u32,
                options.as_mut_ptr()
            ),
            SidereonStatus::Ok
        );
        let options = options.assume_init();
        let core_options: ContinuityOptions =
            continuity_options_with_orbit_tolerance_from_c("test", &options, ptr::null()).unwrap();
        let checked = |samples: &[SidereonPreciseEphemerisSampleV2]| -> serde_json::Value {
            let bytes = rows(|out, len, written, required| {
                sidereon_check_sample_continuity_json(
                    samples.as_ptr(),
                    samples.len(),
                    &options,
                    ptr::null(),
                    out,
                    len,
                    written,
                    required,
                )
            });
            let core: Vec<_> = samples
                .iter()
                .map(|row| precise_sample_from_c_v2("test", row).unwrap())
                .collect();
            let assessment = assess_continuity(&core, &core_options).unwrap();
            let json: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
            assert_eq!(json, continuity_report_json(&assessment));
            json
        };
        assert_eq!(checked(&samples)["defects"], serde_json::json!([]));
        samples[40].position_ecef_m[0] += 5.0e6;
        assert_ne!(checked(&samples)["defects"], serde_json::json!([]));

        let (mut written, mut required) = (1, 1);
        assert_eq!(
            sidereon_check_sample_continuity_json(
                samples.as_ptr(),
                0,
                &options,
                ptr::null(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(last_error().contains("samples must not be empty"));
        let mut unlimited = options;
        unlimited.speed_bound_kind = SidereonSp3SpeedBoundKind::ExplicitMaxSpeed as u32;
        unlimited.explicit_max_speed_m_s = f64::NAN;
        assert_eq!(
            sidereon_check_sample_continuity_json(
                samples.as_ptr(),
                samples.len(),
                &unlimited,
                ptr::null(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
    }
}

#[test]
fn clocks_are_interpolated_with_cubics_on_request() {
    let sp3 = loaded(&text(
        "tests/fixtures/sp3/IGS0OPSFIN_20261200945_02H30M_15M_ORB.SP3",
    ));
    let samples = samples_of(&sp3);
    unsafe {
        let accuracies = rows(|out, len, written, required| {
            sidereon_sp3_positioning_accuracy_samples(&sp3, out, len, written, required)
        });
        let core: Vec<_> = samples
            .iter()
            .map(|row| precise_sample_from_c_v2("test", row).unwrap())
            .collect();
        let expected = PreciseEphemerisSamples::from_cubic_clock_samples(core.clone()).unwrap();
        let linear = PreciseEphemerisSamples::from_samples(core).unwrap();
        let g01 = CString::new("G01").unwrap();
        let satellite = parse_satellite_token("test", g01.as_ptr()).unwrap();
        let t = sp3.inner.epochs_j2000_seconds()[4] + 400.0;
        for accuracy in [ptr::null(), accuracies.as_ptr()] {
            let mut handle = ptr::null_mut();
            let mut error = MaybeUninit::uninit();
            assert_eq!(
                sidereon_precise_ephemeris_samples_from_cubic_clock_samples(
                    samples.as_ptr(),
                    accuracy,
                    samples.len(),
                    0.0,
                    &mut handle,
                    error.as_mut_ptr()
                ),
                SidereonStatus::Ok
            );
            let state = |source: &PreciseEphemerisSamples| {
                source.observable_state_at_j2000_s(satellite, t).unwrap()
            };
            let cubic = state(&(*handle).inner);
            assert_eq!(cubic, state(&expected));
            assert_ne!(cubic.clock_s, state(&linear).clock_s);
            sidereon_precise_ephemeris_samples_free(handle);
        }

        let mut handle = ptr::null_mut();
        let mut error = MaybeUninit::<SidereonPreciseSamplesError>::uninit();
        assert_eq!(
            sidereon_precise_ephemeris_samples_from_cubic_clock_samples(
                [samples[0], samples[0]].as_ptr(),
                ptr::null(),
                2,
                0.0,
                &mut handle,
                error.as_mut_ptr()
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(handle.is_null());
        let error = error.assume_init();
        assert_eq!(
            error.kind,
            SidereonPreciseSamplesErrorKind::NonMonotonicEpochs
        );
        assert_eq!(token(&error.satellite), token(&samples[0].sat));
    }
}

#[test]
fn a_store_gives_back_the_epochs_and_records_of_its_product() {
    let sp3 = loaded(&velocity_text());
    unsafe {
        let mut kind = MaybeUninit::uninit();
        let kind_out = kind.as_mut_ptr();
        let bytes = rows(|out, len, written, required| {
            sidereon_sp3_precise_interpolant_artifact_bytes(
                &sp3, kind_out, out, len, written, required,
            )
        });
        let mut artifact = ptr::null_mut();
        assert_eq!(
            sidereon_precise_interpolant_artifact_open_owned(
                bytes.as_ptr(),
                bytes.len(),
                kind_out,
                &mut artifact
            ),
            SidereonStatus::Ok
        );
        let epochs = rows(|out, len, written, required| {
            sidereon_precise_interpolant_artifact_product_epochs(
                artifact, out, len, written, required,
            )
        });
        let expected = (*artifact).inner.product_epochs().unwrap();
        assert_eq!(epochs.len(), sp3.inner.epoch_count());
        for (epoch, expected) in epochs.iter().zip(&expected) {
            assert!(same_epoch(epoch, expected));
        }
        let g03 = CString::new("G03").unwrap();
        let satellite = parse_satellite_token("test", g03.as_ptr()).unwrap();
        let records = rows(|out, len, written, required| {
            sidereon_precise_interpolant_artifact_product_records(
                artifact,
                g03.as_ptr(),
                out,
                len,
                written,
                required,
            )
        });
        let expected = (*artifact).inner.product_records(satellite).unwrap();
        assert_eq!(records.len(), expected.len());
        for (record, expected) in records.iter().zip(&expected) {
            assert_eq!(record.epoch_index, expected.epoch_index);
            assert_eq!(
                record.has_position_ecef_m.then_some(record.position_ecef_m),
                expected.position_ecef_m
            );
            assert_eq!(
                record.has_clock_s.then_some(record.clock_s),
                expected.clock_s
            );
            assert_eq!(record.clock_event, expected.clock_event);
        }

        let e01 = CString::new("E01").unwrap();
        let (mut written, mut required) = (1, 1);
        assert_eq!(
            sidereon_precise_interpolant_artifact_product_records(
                artifact,
                e01.as_ptr(),
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        assert!(last_error().contains("no records of E01"));

        let mut mapped = true;
        assert_eq!(
            sidereon_precise_interpolant_artifact_is_memory_mapped(artifact, &mut mapped),
            SidereonStatus::Ok
        );
        assert!(!mapped);
        sidereon_precise_interpolant_artifact_free(artifact);
        assert_eq!(
            sidereon_precise_interpolant_artifact_is_memory_mapped(ptr::null(), &mut mapped),
            SidereonStatus::NullPointer
        );
    }
}
