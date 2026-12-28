//! What a bias product states besides its records, receiver biases and the code bias of an
//! ionosphere-free pair, against the engine.

use super::*;
use crate::bias::*;
use crate::bias_records::*;
use sidereon_core::bias::{BiasLookup, BiasSet};
use std::mem::MaybeUninit;

const F1_HZ: f64 = 1_575_420_000.0;
const F2_HZ: f64 = 1_227_600_000.0;

/// A row of BIAS/SOLUTION valid on day 152 of 2026, columns of the format.
fn row(prn: &str, station: &str, obs: &str, value_ns: &str, end: &str) -> String {
    format!(
        " OSB  {:<4} {prn:<3} {station:<9} {obs:<4} {:<4} 2026:152:00000 {end} ns   {value_ns:>21} {:>11}",
        "", "", "0.0100"
    )
}

fn product() -> String {
    let day = "2026:153:00000";
    let rows = [
        row("G01", "", "C1C", "1.7861", day),
        row("G01", "", "C1W", "-14.7516", day),
        row("G01", "", "C2L", "-1.2893", day),
        row("G01", "", "C2W", "12.1730", day),
        row("G", "ABMF00GLP", "C1C", "1.0", day),
        row("G", "ABMF00FRA", "C1C", "2.0", day),
        row("G", "WTZZ", "C1C", "5.5", day),
        row("G", "WTZZ", "C2W", "3.5", day),
        row("G01", "ALGO00CAN", "C1C", "4.0", day),
        // No end.
        row("G02", "", "C1C", "7.0", "0000:000:00000"),
        // A value that does not read.
        row("G03", "", "C1C", "1.x", day),
    ];
    format!(
        "%=BIA 1.00 TST 2026:182:31588 TST 2026:152:00000 2026:182:00000 A 00000011\n\
         * A comment\n\
         +FILE/REFERENCE\n \
         DESCRIPTION        Made-up numbers\n\
         -FILE/REFERENCE\n\
         +BIAS/DESCRIPTION\n \
         BIAS_MODE                               ABSOLUTE\n \
         TIME_SYSTEM                             G\n \
         SATELLITE_CLOCK_REFERENCE_OBSERVABLES   R  C1P  C2P\n \
         SATELLITE_CLOCK_REFERENCE_OBSERVABLES   G  C1W  C2W\n\
         -BIAS/DESCRIPTION\n\
         +BIAS/SOLUTION\n\
         {}\n\
         -BIAS/SOLUTION\n\
         %=ENDBIA\n",
        rows.join("\n")
    )
}

struct Handle(*mut SidereonBiasSet);

impl Handle {
    fn read(text: &str) -> Self {
        let mut set = ptr::null_mut();
        let status =
            unsafe { sidereon_bias_sinex_parse_lossy(text.as_ptr(), text.len(), &mut set) };
        assert_eq!(status, SidereonStatus::Ok);
        Self(set)
    }

    fn core(&self) -> &BiasSet {
        unsafe { &(*self.0).inner }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { sidereon_bias_set_free(self.0) }
    }
}

/// Asks for the size, then copies.
fn text(read: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus) -> Vec<u8> {
    let (mut written, mut required) = (0, 0);
    assert_eq!(
        read(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok
    );
    let mut out = vec![0; required];
    assert_eq!(
        read(out.as_mut_ptr(), out.len(), &mut written, &mut required),
        SidereonStatus::Ok
    );
    assert_eq!((written, required), (out.len(), out.len()));
    out
}

fn value<T>(read: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::uninit();
    assert_eq!(read(out.as_mut_ptr()), SidereonStatus::Ok);
    unsafe { out.assume_init() }
}

fn epoch(day_of_year: u16, second_of_day: u32) -> SidereonBiasEpoch {
    SidereonBiasEpoch {
        year: 2026,
        day_of_year,
        second_of_day,
    }
}

type Answer = (SidereonStatus, SidereonBiasLookup, Vec<usize>);

fn answer(
    call: impl FnOnce(*mut SidereonBiasLookup, *mut usize, usize, *mut usize, usize) -> SidereonStatus,
) -> Answer {
    let mut out = MaybeUninit::uninit();
    let (mut records, mut overridden) = ([usize::MAX; 8], [0; 8]);
    let status = call(
        out.as_mut_ptr(),
        records.as_mut_ptr(),
        8,
        overridden.as_mut_ptr(),
        8,
    );
    let out: SidereonBiasLookup = unsafe { out.assume_init() };
    let count = out.record_count.min(8);
    (status, out, records[..count].to_vec())
}

fn check(answer: Answer, want: &BiasLookup) {
    let (status, out, records) = answer;
    assert_eq!(status, SidereonStatus::Ok);
    match want {
        BiasLookup::Ambiguous { records: want } => {
            assert_eq!(out.status, SidereonBiasLookupStatus::Ambiguous);
            assert_eq!(&records, want);
        }
        BiasLookup::Absent => assert_eq!(out.status, SidereonBiasLookupStatus::Absent),
        want => {
            assert_eq!(out.status, SidereonBiasLookupStatus::Available);
            assert_eq!(out.value.to_bits(), want.value().unwrap().to_bits());
        }
    }
}

#[test]
fn header_rows_and_reference_observables_match_the_engine() {
    let handle = Handle::read(&product());
    let (set, core) = (handle.0, handle.core());
    unsafe {
        let header: SidereonBiasHeaderInfo = value(|out| sidereon_bias_set_header(set, out));
        assert!(header.has_sinex_header && header.has_creation_epoch);
        assert_eq!(header.stated_texts, 0x1ff);
        assert_eq!(
            (
                header.creation_epoch.year,
                header.creation_epoch.day_of_year,
                header.creation_epoch.second_of_day
            ),
            (2026, 182, 31_588)
        );
        assert_eq!(
            (header.has_estimate_count, header.estimate_count),
            (true, 11)
        );
        assert_eq!(
            (header.file_reference_count, header.description_count),
            (1, 4)
        );
        assert!(!header.has_dcb_meta);
        for (part, want) in [
            "1.00",
            "TST",
            "2026:182:31588",
            "TST",
            "2026:152:00000",
            "2026:182:00000",
            "A",
            "00000011",
            "G",
        ]
        .into_iter()
        .enumerate()
        {
            let got = text(|out, len, written, required| {
                sidereon_bias_set_header_text(set, part as u32, out, len, written, required)
            });
            assert_eq!(str::from_utf8(&got).unwrap(), want);
        }
        let (mut written, mut required) = (0, 0);
        assert_eq!(
            sidereon_bias_set_header_text(set, 9, ptr::null_mut(), 0, &mut written, &mut required),
            SidereonStatus::InvalidArgument
        );
        for (index, want) in core.header().description.iter().enumerate() {
            let block = SidereonBiasHeaderBlock::Description as u32;
            let row: SidereonBiasHeaderRow =
                value(|out| sidereon_bias_set_header_row(set, block, index, out));
            assert_eq!(
                (row.keyword_len, row.value_len, row.line),
                (want.keyword.len(), want.value.len(), want.line)
            );
            let part = |is_value| {
                text(|out, len, written, required| {
                    sidereon_bias_set_header_row_text(
                        set, block, index, is_value, out, len, written, required,
                    )
                })
            };
            assert_eq!(part(false), want.keyword.as_bytes());
            assert_eq!(part(true), want.value.as_bytes());
        }
        let mut row = MaybeUninit::uninit();
        for (block, index) in [(1, 4), (2, 0)] {
            assert_eq!(
                sidereon_bias_set_header_row(set, block, index, row.as_mut_ptr()),
                SidereonStatus::InvalidArgument
            );
        }
        let mut rows = [MaybeUninit::<SidereonBiasClockReference>::uninit(); 3];
        assert_eq!(
            sidereon_bias_set_clock_reference(
                set,
                rows[0].as_mut_ptr(),
                rows.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (2, 2));
        let got: Vec<_> = rows[..2]
            .iter()
            .map(|row| {
                let row = row.assume_init();
                (
                    row.system,
                    CStr::from_ptr(row.obs1.as_ptr())
                        .to_str()
                        .unwrap()
                        .to_string(),
                    CStr::from_ptr(row.obs2.as_ptr())
                        .to_str()
                        .unwrap()
                        .to_string(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                (SidereonGnssSystem::Gps as u32, "C1W".into(), "C2W".into()),
                (
                    SidereonGnssSystem::Glonass as u32,
                    "C1P".into(),
                    "C2P".into()
                ),
            ]
        );
    }
}

#[test]
fn every_line_is_accounted_for() {
    let product = product();
    let handle = Handle::read(&product);
    let (set, core) = (handle.0, handle.core());
    unsafe {
        let counts: SidereonBiasLineCounts = value(|out| sidereon_bias_set_line_counts(set, out));
        assert_eq!(counts.lines, product.lines().count());
        assert_eq!((counts.records, counts.skipped), (10, 1));
        assert_eq!(
            counts.lines,
            counts.header_footer
                + counts.comments
                + counts.blank
                + counts.block_delimiters
                + counts.info_rows
                + counts.records
                + counts.skipped
                + counts.block_body
                + counts.other
        );
        let mut skipped_at = usize::MAX;
        for (index, want) in product.lines().enumerate() {
            let line: SidereonBiasSourceLine =
                value(|out| sidereon_bias_set_source_line(set, index, out));
            assert_eq!(line.number, index + 1);
            assert!(line.is_utf8);
            assert_eq!(line.terminator, SidereonBiasLineTerminator::Lf as u32);
            assert_eq!(line.byte_len, want.len());
            let bytes = text(|out, len, written, required| {
                sidereon_bias_set_source_line_bytes(set, index, out, len, written, required)
            });
            assert_eq!(bytes, want.as_bytes());
            if line.role == SidereonBiasLineRole::Record as u32 {
                assert!(line.has_index);
                assert_eq!(core.records()[line.index].line, Some(line.number));
            }
            if line.role == SidereonBiasLineRole::Skipped as u32 {
                assert_eq!((line.has_index, line.index), (true, 0));
                skipped_at = index;
            }
        }
        let skipped: SidereonBiasSkippedLine =
            value(|out| sidereon_bias_set_skipped_line(set, 0, out));
        assert_eq!(
            (skipped.source_line, skipped.number),
            (skipped_at, skipped_at + 1)
        );
        assert_eq!(
            skipped.reason,
            SidereonRecordSkipReason::MalformedField as u32
        );
        let detail = text(|out, len, written, required| {
            sidereon_bias_set_skipped_line_detail(set, 0, out, len, written, required)
        });
        assert_eq!(detail.len(), skipped.detail_len);
        assert!(!detail.is_empty());
        let mut out = MaybeUninit::uninit();
        assert_eq!(
            sidereon_bias_set_skipped_line(set, 1, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            out.assume_init().reason,
            SidereonRecordSkipReason::NotStated as u32
        );
        let mut line = MaybeUninit::uninit();
        assert_eq!(
            sidereon_bias_set_source_line(set, counts.lines, line.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let reference: SidereonBiasSlopeReference =
            value(|out| sidereon_bias_set_record_slope_reference(set, 0, out));
        assert_eq!(
            reference.kind,
            SidereonBiasSlopeReferenceKind::Midpoint as u32
        );
        assert_eq!(
            (reference.start.day_of_year, reference.end.day_of_year),
            (152, 153)
        );
        let reference: SidereonBiasSlopeReference =
            value(|out| sidereon_bias_set_record_slope_reference(set, 9, out));
        assert_eq!(reference.kind, SidereonBiasSlopeReferenceKind::Start as u32);
        assert_eq!(
            (reference.start.day_of_year, reference.end.day_of_year),
            (152, 0)
        );
    }
}

#[test]
fn receiver_biases_match_the_engine() {
    let handle = Handle::read(&product());
    let (set, core) = (handle.0, handle.core());
    let at = epoch(152, 3600);
    let instant = bias_epoch_to_instant("test", core, at, None)
        .unwrap()
        .unwrap();
    let gps = SidereonGnssSystem::Gps as u32;
    let query = |station: &CStr, sat: Option<&CStr>| SidereonReceiverBiasQuery {
        station: station.as_ptr(),
        system: gps,
        sat_id: sat.map_or(ptr::null(), CStr::as_ptr),
        epoch: at,
        has_time_scale: false,
        time_scale: 0,
    };
    let osb = |query: &SidereonReceiverBiasQuery, obs: &CStr| {
        answer(|out, records, len, overridden, overridden_len| unsafe {
            sidereon_bias_set_receiver_code_osb_seconds(
                set,
                query,
                obs.as_ptr(),
                out,
                records,
                len,
                overridden,
                overridden_len,
            )
        })
    };
    let dsb = |query: &SidereonReceiverBiasQuery| {
        answer(|out, records, len, overridden, overridden_len| unsafe {
            sidereon_bias_set_receiver_code_dsb_seconds(
                set,
                query,
                c"C1C".as_ptr(),
                c"C2W".as_ptr(),
                out,
                records,
                len,
                overridden,
                overridden_len,
            )
        })
    };
    let sat: GnssSatelliteId = "G01".parse().unwrap();
    for station in [
        c"ABMF00GLP",
        c"abmf00fra",
        c"ABMF",
        c"ABMF00XXX",
        c"WTZZ00DEU",
    ] {
        let name = station.to_str().unwrap();
        check(
            osb(&query(station, None), c"C1C"),
            &core.receiver_code_osb_seconds(GnssSystem::Gps, name, "C1C", instant),
        );
    }
    check(
        dsb(&query(c"WTZZ", None)),
        &core.receiver_code_dsb_seconds(GnssSystem::Gps, "WTZZ", "C1C", "C2W", instant),
    );
    check(
        osb(&query(c"ALGO", Some(c"G01")), c"C1C"),
        &core.sat_receiver_code_osb_seconds(sat, "ALGO", "C1C", instant),
    );
    check(
        dsb(&query(c"ALGO", Some(c"G01"))),
        &core.sat_receiver_code_dsb_seconds(sat, "ALGO", "C1C", "C2W", instant),
    );
    // Two stations answer for the short name.
    assert_eq!(osb(&query(c"ABMF", None), c"C1C").2, [4, 5]);
    assert_eq!(
        osb(&query(c"WTZZ", None), c"C1C").1.value.to_bits(),
        (5.5_f64 * 1e-9).to_bits()
    );
    let refused = |query: &SidereonReceiverBiasQuery| {
        let (status, out, _) = osb(query, c"C1C");
        assert_eq!(out.status, SidereonBiasLookupStatus::Unknown);
        status
    };
    assert_eq!(
        refused(&query(c"ALGO", Some(c"E01"))),
        SidereonStatus::InvalidArgument
    );
    let mut unnamed = query(c"ALGO", None);
    unnamed.station = ptr::null();
    assert_eq!(refused(&unnamed), SidereonStatus::NullPointer);
}

#[test]
fn the_code_bias_of_a_pair_matches_the_engine() {
    let handle = Handle::read(&product());
    let (set, core) = (handle.0, handle.core());
    let at = epoch(152, 3600);
    let instant = bias_epoch_to_instant("test", core, at, None)
        .unwrap()
        .unwrap();
    let query = |obs1: &CStr, obs2: &CStr| SidereonBiasCodeModelQuery {
        sat_id: c"G01".as_ptr(),
        obs1: obs1.as_ptr(),
        obs2: obs2.as_ptr(),
        f1_hz: F1_HZ,
        f2_hz: F2_HZ,
        reference_obs1: c"C1W".as_ptr(),
        reference_obs2: c"C2W".as_ptr(),
        has_glonass_channel: false,
        glonass_channel: 0,
        epoch: at,
        has_time_scale: true,
        time_scale: SidereonTimeScale::Gpst as u32,
    };
    let model = |query: &SidereonBiasCodeModelQuery| {
        answer(|out, records, len, overridden, overridden_len| unsafe {
            sidereon_bias_set_code_bias_model_m(
                set,
                query,
                out,
                records,
                len,
                overridden,
                overridden_len,
            )
        })
    };
    let sat: GnssSatelliteId = "G01".parse().unwrap();
    for (obs1, obs2) in [(c"C1C", c"C2L"), (c"C1W", c"C2W"), (c"C1C", c"C2X")] {
        let want = core.code_bias_model_m(
            sat,
            (obs1.to_str().unwrap(), obs2.to_str().unwrap()),
            (F1_HZ, F2_HZ),
            None,
            ("C1W", "C2W"),
            instant,
        );
        check(model(&query(obs1, obs2)), &want);
    }
    assert_eq!(model(&query(c"C1W", c"C2W")).1.value, 0.0);
    let (mut alpha, mut beta) = (0.0, 0.0);
    unsafe {
        assert_eq!(
            sidereon_bias_ionosphere_free_coefficients(F1_HZ, F2_HZ, &mut alpha, &mut beta),
            SidereonStatus::Ok
        );
        assert_eq!(
            Some((alpha, beta)),
            sidereon_core::bias::ionosphere_free_coefficients(F1_HZ, F2_HZ)
        );
        for (f1, f2) in [(F1_HZ, F1_HZ), (0.0, F2_HZ), (F1_HZ, f64::NAN)] {
            assert_eq!(
                sidereon_bias_ionosphere_free_coefficients(f1, f2, &mut alpha, &mut beta),
                SidereonStatus::InvalidArgument
            );
        }
    }
    let mut channel = query(c"C1C", c"C2L");
    channel.has_glonass_channel = true;
    let mut equal = query(c"C1C", c"C2L");
    equal.f2_hz = F1_HZ;
    for query in [channel, equal] {
        let (status, out, _) = model(&query);
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(out.status, SidereonBiasLookupStatus::Unknown);
    }
}

/// The station column of Bias-SINEX has no place for a DOMES number; a product that names its
/// receivers by the code alone is written.
#[test]
fn receivers_with_domes_numbers_have_no_place_in_bias_sinex() {
    for (station, fits) in [("ALGO 40104M002  ", false), ("ALGO            ", true)] {
        let dcb = format!(
            "CODE'S MONTHLY GNSS P1-C1 DCB SOLUTION, YEAR 2026, MONTH 06      01-JUL-26 00:00\n\
             --------------------------------------------------------------------------------\n\n\
             DIFFERENTIAL (P1-C1) CODE BIASES FOR SATELLITES AND RECEIVERS:\n\n\
             PRN / STATION NAME        VALUE (NS)  RMS (NS)\n\
             ***   ****************    *****.***   *****.***\n\
             G01                           2.375       0.035\n\
             G     {station}        -1.365       0.012\n"
        );
        unsafe {
            let mut set = ptr::null_mut();
            assert_eq!(
                sidereon_code_dcb_parse(dcb.as_ptr(), dcb.len(), ptr::null(), &mut set),
                SidereonStatus::Ok
            );
            let handle = Handle(set);
            assert_eq!(handle.core().records().len(), 2);
            let header = SidereonBiasSinexHeader {
                file_agency: c"TST".as_ptr(),
                creation_epoch: epoch(182, 0),
                data_agency: c"TST".as_ptr(),
                has_start: true,
                start: epoch(152, 0),
                has_end: false,
                end: epoch(0, 0),
            };
            assert_eq!(
                sidereon_bias_set_set_sinex_header(set, &header),
                SidereonStatus::Ok
            );
            let (mut written, mut required) = (0, 0);
            let status =
                sidereon_bias_sinex_to_text(set, ptr::null_mut(), 0, &mut written, &mut required);
            assert_eq!(status == SidereonStatus::Ok, fits);
            if !fits {
                let text = crate::source_positioning_tests::last_message();
                assert!(text.contains("DOMES"), "{text}");
            }
        }
    }
}

#[test]
fn a_header_and_metadata_can_be_given_to_a_set() {
    let dcb = "CODE'S MONTHLY GNSS P1-C1 DCB SOLUTION, YEAR 2026, MONTH 06      01-JUL-26 00:00\n\
        --------------------------------------------------------------------------------\n\n\
        DIFFERENTIAL (P1-C1) CODE BIASES FOR SATELLITES AND RECEIVERS:\n\n\
        PRN / STATION NAME        VALUE (NS)  RMS (NS)\n\
        ***   ****************    *****.***   *****.***\n\
        G01                           2.375       0.035\n\
        G02                           1.278       0.012\n";
    unsafe {
        let mut set = ptr::null_mut();
        assert_eq!(
            sidereon_code_dcb_parse(dcb.as_ptr(), dcb.len(), ptr::null(), &mut set),
            SidereonStatus::Ok
        );
        let handle = Handle(set);
        let meta: SidereonBiasDcbMeta = value(|out| sidereon_bias_set_dcb_meta(set, out));
        assert_eq!((meta.year, meta.month), (2026, 6));
        assert_eq!(CStr::from_ptr(meta.obs1.as_ptr()), c"P1");
        assert_eq!(CStr::from_ptr(meta.obs2.as_ptr()), c"C1");
        let mut header = SidereonBiasSinexHeader {
            file_agency: c"TST".as_ptr(),
            creation_epoch: epoch(182, 0),
            data_agency: c"TST".as_ptr(),
            has_start: true,
            start: epoch(152, 0),
            has_end: false,
            end: epoch(0, 0),
        };
        let mut wrong = header;
        wrong.file_agency = c"LONG".as_ptr();
        assert_ne!(
            sidereon_bias_set_set_sinex_header(set, &wrong),
            SidereonStatus::Ok
        );
        assert!(handle.core().header().sinex.is_none());
        assert_eq!(
            sidereon_bias_set_set_sinex_header(set, &header),
            SidereonStatus::Ok
        );
        let written = text(|out, len, written, required| {
            sidereon_bias_sinex_to_text(set, out, len, written, required)
        });
        assert_eq!(
            str::from_utf8(&written).unwrap(),
            sidereon_core::bias::write_bias_sinex(handle.core()).unwrap()
        );
        let back = Handle::read(str::from_utf8(&written).unwrap());
        assert_eq!(back.core().records().len(), 2);
        // A set that was read from Bias-SINEX has a line of its own.
        header.has_start = false;
        assert_ne!(
            sidereon_bias_set_set_sinex_header(back.0, &header),
            SidereonStatus::Ok
        );
        let mut out = MaybeUninit::uninit();
        assert_eq!(
            sidereon_bias_set_dcb_meta(back.0, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let mut options = MaybeUninit::uninit();
        assert_eq!(
            sidereon_code_dcb_options_init(options.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut options: SidereonCodeDcbOptions = options.assume_init();
        (options.obs1, options.obs2) = (c"P1".as_ptr(), c"C1".as_ptr());
        (options.year, options.month) = (2026, 7);
        options.time_scale = SidereonTimeScale::Gpst as u32;
        assert_ne!(
            sidereon_bias_set_set_dcb_meta(back.0, &options),
            SidereonStatus::Ok
        );
        assert!(back.core().header().dcb_meta.is_none());
        options.month = 6;
        assert_eq!(
            sidereon_bias_set_set_dcb_meta(back.0, &options),
            SidereonStatus::Ok
        );
        let meta: SidereonBiasDcbMeta = value(|out| sidereon_bias_set_dcb_meta(back.0, out));
        assert_eq!((meta.year, meta.month), (2026, 6));
    }
}
