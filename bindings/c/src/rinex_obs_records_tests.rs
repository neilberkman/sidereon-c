use super::*;
use sidereon_core::rinex::crinex::{
    encode_stream, parse_stream, CrinexVersion, EpochRecord, ObsEpoch as CrinexObsEpoch, ObsStream,
    SatRecord,
};
use sidereon_core::rinex::observations::RinexObs as CoreObs;
use sidereon_core::rinex::qc::ObsHeaderEdit;

const TABLE_A7: &[u8] = include_bytes!("../tests/fixtures/obs/rinex211_table_a7_example.rnx");
const CLOCKS: &[u8] = include_bytes!("../tests/fixtures/obs/crinex_event_clocks_v3.rnx");
const ESBC: &[u8] =
    include_bytes!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.rnx");
const ESBC_CRX: &[u8] =
    include_bytes!("../tests/fixtures/obs/ESBC00DNK_R_20201770000_01D_30S_MO_trim.crx");
const ALGO_CRX: &[u8] = include_bytes!("../tests/fixtures/obs/algo0010_2015001_v1_trim.crx");

fn parse(text: &[u8]) -> (SidereonRinexObs, CoreObs) {
    let core = CoreObs::parse(std::str::from_utf8(text).unwrap()).unwrap();
    (
        SidereonRinexObs {
            inner: core.clone(),
        },
        core,
    )
}

fn value<T>(read: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = std::mem::MaybeUninit::<T>::uninit();
    assert_eq!(read(out.as_mut_ptr()), SidereonStatus::Ok);
    unsafe { out.assume_init() }
}

/// The size query and the copy of a list.
fn list<T: Copy>(read: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus) -> Vec<T> {
    let (mut written, mut required) = (9, 9);
    assert_eq!(
        read(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok
    );
    assert_eq!(written, 0);
    let mut out = Vec::<T>::with_capacity(required);
    if required > 0 {
        let status = read(out.as_mut_ptr(), required, &mut written, &mut required);
        assert_eq!(status, SidereonStatus::Ok);
    }
    assert_eq!(written, required);
    unsafe { out.set_len(required) };
    out
}

fn text(read: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus) -> String {
    String::from_utf8(list(read)).unwrap()
}

fn c_text(raw: &[c_char]) -> String {
    unsafe { std::ffi::CStr::from_ptr(raw.as_ptr()) }
        .to_str()
        .unwrap()
        .to_owned()
}

fn message() -> String {
    crate::source_positioning_tests::last_message()
}

#[test]
fn an_epoch_gives_its_clock_events_and_cycle_slips() {
    for bytes in [TABLE_A7, CLOCKS, ESBC] {
        let (obs, core) = parse(bytes);
        for (index, want) in core.epochs().iter().enumerate() {
            let got: SidereonRinexObsEpochV2 =
                value(|out| unsafe { sidereon_rinex_obs_epoch_v2(&obs, index, out) });
            assert_eq!(got.has_epoch, want.epoch.is_some());
            if let Some(time) = want.epoch {
                assert_eq!(
                    (got.epoch.year, got.epoch.minute, got.epoch.second),
                    (time.year, i32::from(time.minute), time.second)
                );
            }
            assert_eq!(
                got.has_receiver_clock_offset_s
                    .then_some(got.receiver_clock_offset_s),
                want.rcv_clock_offset_s
            );
            assert_eq!(
                got.has_picoseconds.then_some(got.picoseconds),
                want.epoch_picoseconds
            );
            assert_eq!(
                (
                    got.flag,
                    got.satellite_count,
                    got.declared_record_count,
                    got.event_record_count,
                    got.cycle_slip_satellite_count
                ),
                (
                    want.flag,
                    want.sats.len(),
                    want.declared_record_count,
                    want.special_records.len(),
                    want.cycle_slips.len()
                )
            );
            for (record, want) in want.special_records.iter().enumerate() {
                assert_eq!(
                    &text(|out, len, written, required| unsafe {
                        sidereon_rinex_obs_epoch_event_record(
                            &obs, index, record, out, len, written, required,
                        )
                    }),
                    want
                );
            }
        }
    }
    let (obs, core) = parse(TABLE_A7);
    let index = core.epochs().iter().position(|epoch| epoch.flag == 6);
    let slips = list(|out, len, written, required| unsafe {
        sidereon_rinex_obs_epoch_cycle_slips(&obs, index.unwrap(), out, len, written, required)
    });
    let stated: Vec<_> = slips
        .iter()
        .filter(|slip| slip.has_value)
        .map(|slip| (c_text(&slip.sat_id.bytes), c_text(&slip.code), slip.value))
        .collect();
    let row = |sat: &str, code: &str, value| (sat.to_owned(), code.to_owned(), value);
    // L1 and L2 of the file, under the codes that the header has them as.
    assert_eq!(
        stated,
        [
            row("G09", "L1C", 0.0),
            row("G09", "L2W", -0.5),
            row("G16", "L1C", 123_456_789.0),
            row("G16", "L2W", -9_876_543.5),
        ]
    );
    assert_eq!(slips.len(), 10);
    assert!(list(|out, len, written, required| unsafe {
        sidereon_rinex_obs_epoch_cycle_slips(&obs, 0, out, len, written, required)
    })
    .is_empty());
    let mut out = std::mem::MaybeUninit::uninit();
    assert_eq!(
        unsafe { sidereon_rinex_obs_epoch_v2(&obs, 999, out.as_mut_ptr()) },
        SidereonStatus::InvalidArgument
    );
}

#[test]
fn values_and_pseudoranges_take_the_stated_codes() {
    let (obs, core) = parse(ESBC);
    let epoch = &core.epochs()[0];
    let gps = SidereonGnssSystem::Gps as u32;
    let galileo = SidereonGnssSystem::Galileo as u32;
    let codes = |system| {
        core.obs_codes(system)
            .unwrap()
            .iter()
            .filter(|code| code.starts_with('C'))
            .map(|code| CString::new(code.as_str()).unwrap())
            .collect::<Vec<_>>()
    };
    let gps_codes = codes(GnssSystem::Gps);
    // The last code first, so that the order shows.
    let gps_list: Vec<_> = gps_codes.iter().rev().map(|code| code.as_ptr()).collect();
    let selection = |system, list: &[*const c_char]| SidereonRinexObsCodeSelection {
        system,
        codes: if list.is_empty() {
            ptr::null()
        } else {
            list.as_ptr()
        },
        code_count: list.len(),
    };
    let values = |selections: &[SidereonRinexObsCodeSelection]| {
        let start = if selections.is_empty() {
            ptr::null()
        } else {
            selections.as_ptr()
        };
        list(|out, len, written, required| unsafe {
            sidereon_rinex_obs_values_with_filter(
                &obs,
                0,
                start,
                selections.len(),
                out,
                len,
                written,
                required,
            )
        })
        .iter()
        .map(|row: &SidereonRinexObsValue| {
            (
                c_text(&row.sat_id.bytes),
                c_text(&row.code),
                row.has_value.then_some(row.value.to_bits()),
            )
        })
        .collect::<Vec<_>>()
    };
    let every = list(|out, len, written, required| unsafe {
        crate::rinex::sidereon_rinex_obs_values(&obs, 0, out, len, written, required)
    });
    assert_eq!(values(&[]).len(), every.len());
    let two = [&gps_list[..1], &[]];
    let got = values(&[selection(gps, two[0]), selection(galileo, two[1])]);
    let code = gps_codes.last().unwrap().to_str().unwrap();
    let filter = RinexObservationFilter::from_entries([
        (GnssSystem::Gps, vec![code.to_owned()]),
        (GnssSystem::Galileo, vec![]),
    ]);
    let want: Vec<_> = rinex_obs_observation_values(&core, epoch, &filter)
        .unwrap()
        .into_iter()
        .flat_map(|(sat, rows)| {
            rows.into_iter()
                .map(move |row| (sat.to_string(), row.code, row.value.map(f64::to_bits)))
        })
        .collect();
    assert_eq!(got, want);
    assert!(got
        .iter()
        .any(|row| row.0.starts_with('G') && row.1 == code));
    assert!(got.iter().any(|row| row.0.starts_with('E')));
    assert!(!got.iter().any(|row| row.0.starts_with('R')));

    let ranges = |selections: &[SidereonRinexObsCodeSelection], keep| {
        let start = if selections.is_empty() {
            ptr::null()
        } else {
            selections.as_ptr()
        };
        list(|out, len, written, required| unsafe {
            sidereon_rinex_obs_pseudoranges_with_policy(
                &obs,
                0,
                start,
                selections.len(),
                keep,
                out,
                len,
                written,
                required,
            )
        })
        .iter()
        .map(|row: &SidereonRinexObsPseudorange| {
            (c_text(&row.sat_id.bytes), row.pseudorange_m.to_bits())
        })
        .collect::<Vec<_>>()
    };
    let core_ranges = |policy: &RinexSignalPolicy| {
        rinex_obs_pseudoranges(&core, epoch, policy)
            .unwrap()
            .into_iter()
            .map(|(sat, range)| (sat.to_string(), range.to_bits()))
            .collect::<Vec<_>>()
    };
    let defaults = RinexSignalPolicy::default_for(core.header().version).unwrap();
    assert_eq!(ranges(&[], true), core_ranges(&defaults));
    let reversed: Vec<_> = gps_codes
        .iter()
        .rev()
        .map(|code| code.to_str().unwrap().to_owned())
        .collect();
    let stated = defaults
        .clone()
        .with_override(GnssSystem::Gps, reversed.clone());
    let own = ranges(&[selection(gps, &gps_list)], true);
    assert_eq!(own, core_ranges(&stated));
    assert_ne!(own, core_ranges(&defaults));
    let mut alone = defaults.clone();
    alone.codes.clear();
    let alone = alone.with_override(GnssSystem::Gps, reversed);
    let only = ranges(&[selection(gps, &gps_list)], false);
    assert_eq!(only, core_ranges(&alone));
    assert!(only.iter().all(|(sat, _)| sat.starts_with('G')));

    let refuse = |selections: &[SidereonRinexObsCodeSelection], keep: Option<bool>, why: &str| {
        let (mut written, mut required) = (9, 9);
        let count = selections.len();
        let start = if count == 0 {
            ptr::null()
        } else {
            selections.as_ptr()
        };
        let status = unsafe {
            match keep {
                Some(keep) => sidereon_rinex_obs_pseudoranges_with_policy(
                    &obs,
                    0,
                    start,
                    count,
                    keep,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                ),
                None => sidereon_rinex_obs_values_with_filter(
                    &obs,
                    0,
                    start,
                    count,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                ),
            }
        };
        assert_ne!(status, SidereonStatus::Ok);
        assert_eq!((written, required), (0, 0));
        assert!(message().contains(why), "{}", message());
    };
    let twice = [selection(gps, &gps_list), selection(gps, &gps_list)];
    refuse(&twice, None, "twice");
    refuse(&twice, Some(true), "twice");
    refuse(&[selection(gps, &[])], Some(true), "codes");
    refuse(&[], Some(false), "keep_defaults");
    refuse(&[selection(99, &gps_list)], None, "system");
    let mut empty = selection(gps, &gps_list);
    empty.code_count = 0;
    refuse(&[empty], None, "codes");
}

#[test]
fn a_header_edit_changes_what_it_states() {
    let (mut obs, mut core) = parse(ESBC);
    let mut edit: SidereonRinexObsHeaderEdit =
        value(|out| unsafe { sidereon_rinex_obs_header_edit_init(out) });
    let mut changes = ptr::null_mut();
    let status = unsafe { sidereon_rinex_obs_edit_header(&mut obs, &edit, &mut changes) };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert!(changes.is_null());

    edit.marker_name = c"SITE A".as_ptr();
    edit.clear_marker_number = true;
    edit.marker_type = c"ROOF".as_ptr();
    edit.observer = c"OBSERVER".as_ptr();
    edit.agency = c"AGENCY".as_ptr();
    edit.receiver_type = c"RECEIVER".as_ptr();
    edit.receiver_version = c"1.2".as_ptr();
    edit.antenna_type = c"ANTENNA         NONE".as_ptr();
    edit.antenna_number = c"77".as_ptr();
    edit.has_antenna_height_m = true;
    edit.antenna_height_m = 1.25;
    edit.has_antenna_eccentricity_en_m = true;
    edit.antenna_eccentricity_en_m = [0.5, -0.25];
    edit.has_approx_position_m = true;
    edit.approx_position_m = [3_582_105.0, 532_590.0, 5_232_755.0];
    let status = unsafe { sidereon_rinex_obs_edit_header(&mut obs, &edit, &mut changes) };
    assert_eq!(status, SidereonStatus::Ok);
    let want = ObsHeaderEdit::new()
        .marker_name("SITE A")
        .clear_marker_number()
        .marker_type("ROOF")
        .observer("OBSERVER")
        .agency("AGENCY")
        .receiver("", "RECEIVER", "1.2")
        .antenna("77", "ANTENNA         NONE")
        .antenna_height_m(1.25)
        .antenna_eccentricity_en_m(0.5, -0.25)
        .approx_position_m([3_582_105.0, 532_590.0, 5_232_755.0])
        .apply(&mut core.header)
        .unwrap();
    assert!(want.len() >= 8);
    assert_eq!(obs.inner.header, core.header);
    assert_eq!(
        value::<usize>(|out| unsafe { sidereon_rinex_obs_header_changes_count(changes, out) }),
        want.len()
    );
    use SidereonRinexObsHeaderChangeText as T;
    for (index, want) in want.iter().enumerate() {
        for (part, want) in [
            (T::Field, Some(want.field)),
            (T::OldValue, want.old_value.as_deref()),
            (T::NewValue, want.new_value.as_deref()),
            (T::Warning, want.warning.as_deref()),
        ] {
            let present = std::cell::Cell::new(false);
            let got = text(|out, len, written, required| unsafe {
                sidereon_rinex_obs_header_changes_text(
                    changes,
                    index,
                    part as u32,
                    present.as_ptr(),
                    out,
                    len,
                    written,
                    required,
                )
            });
            assert_eq!(present.get().then_some(got.as_str()), want);
        }
    }
    assert!(want.iter().any(|change| change.warning.is_some()));
    let (mut present, mut written, mut required) = (true, 1, 1);
    let mut short = 7;
    let status = unsafe {
        sidereon_rinex_obs_header_changes_text(
            changes,
            0,
            T::Field as u32,
            &mut present,
            &mut short,
            1,
            &mut written,
            &mut required,
        )
    };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert_eq!(
        (present, short, written, required),
        (false, 7, 0, want[0].field.len())
    );
    unsafe { sidereon_rinex_obs_header_changes_free(changes) };

    // The same edit again changes nothing.
    let status = unsafe { sidereon_rinex_obs_edit_header(&mut obs, &edit, &mut changes) };
    assert_eq!(status, SidereonStatus::Ok);
    let count: usize =
        value(|out| unsafe { sidereon_rinex_obs_header_changes_count(changes, out) });
    assert_eq!(count, 0);
    unsafe { sidereon_rinex_obs_header_changes_free(changes) };

    let empty: SidereonRinexObsHeaderEdit =
        value(|out| unsafe { sidereon_rinex_obs_header_edit_init(out) });
    let mut refuse = |set: &dyn Fn(&mut SidereonRinexObsHeaderEdit)| {
        let mut edit = empty;
        set(&mut edit);
        changes = ptr::without_provenance_mut(8);
        let status = unsafe { sidereon_rinex_obs_edit_header(&mut obs, &edit, &mut changes) };
        assert_ne!(status, SidereonStatus::Ok);
        assert!(changes.is_null());
        assert_eq!(obs.inner.header, core.header);
    };
    refuse(&|edit| {
        edit.marker_number = c"1".as_ptr();
        edit.clear_marker_number = true;
    });
    refuse(&|edit| edit.receiver_number = c"1".as_ptr());
    refuse(&|edit| edit.receiver_version = c"1".as_ptr());
    refuse(&|edit| edit.antenna_number = c"1".as_ptr());
    refuse(&|edit| edit.observer = c"".as_ptr());
    refuse(&|edit| {
        edit.agency = c"AGENCY".as_ptr();
        edit.observer = c"TEXT OF MORE THAN TWENTY".as_ptr();
    });
    refuse(&|edit| {
        edit.has_antenna_height_m = true;
        edit.antenna_height_m = f64::NAN;
    });
}

#[test]
fn a_series_gives_its_multipath() {
    let (_, core) = parse(ESBC);
    let mut series = Vec::new();
    let sat = "G05".parse().unwrap();
    let (f1, f2) = (1575.42e6, 1227.6e6);
    for epoch in core.epochs() {
        let Some(values) = epoch.sats.get(&sat) else {
            continue;
        };
        let codes = core.obs_codes(GnssSystem::Gps).unwrap();
        let find = |code: &str| {
            let index = codes.iter().position(|known| known == code)?;
            values[index].value
        };
        let (Some(p), Some(l1), Some(l2)) = (find("C1C"), find("L1C"), find("L2W")) else {
            continue;
        };
        let (l1, l2) = (l1 * 299_792_458.0 / f1, l2 * 299_792_458.0 / f2);
        let got: f64 =
            value(|out| unsafe { sidereon_multipath_combination_m(p, l1, l2, f1, f2, out) });
        assert_eq!(
            got,
            sidereon_core::observation_qc::mp_combination(p, l1, l2, f1, f2)
        );
        series.push(got);
    }
    assert!(!series.is_empty());
    // An independent series: the mean is 2 and the deviations are 1.
    let two = [1.0, 3.0, 1.0, 3.0];
    let rms: f64 =
        value(|out| unsafe { sidereon_multipath_arc_rms_m(two.as_ptr(), two.len(), out) });
    assert_eq!(rms, 1.0);
    let rms: f64 =
        value(|out| unsafe { sidereon_multipath_arc_rms_m(series.as_ptr(), series.len(), out) });
    assert_eq!(
        rms,
        sidereon_core::observation_qc::arc_multipath_rms(&series)
    );

    let mut out = 5.0;
    for (p, l, fi, fj) in [
        (f64::NAN, 1.0, f1, f2),
        (1.0, f64::INFINITY, f1, f2),
        (1.0, 1.0, 0.0, f2),
        (1.0, 1.0, f1, -f2),
        (1.0, 1.0, f1, f1),
    ] {
        let status = unsafe { sidereon_multipath_combination_m(p, l, 1.0, fi, fj, &mut out) };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert_eq!(out, 0.0);
    }
    for list in [&[][..], &[f64::NAN], &[f64::MAX, -f64::MAX]] {
        let status = unsafe { sidereon_multipath_arc_rms_m(list.as_ptr(), list.len(), &mut out) };
        assert_ne!(status, SidereonStatus::Ok);
    }
}

fn parse_crinex(bytes: &[u8]) -> *mut SidereonCrinexStream {
    value(|out| unsafe { sidereon_crinex_stream_parse(bytes.as_ptr(), bytes.len(), out) })
}

/// Everything that the functions tell about a stream.
fn read_stream(stream: *const SidereonCrinexStream) -> ObsStream {
    let info: SidereonCrinexStreamInfo =
        value(|out| unsafe { sidereon_crinex_stream_info(stream, out) });
    let line = |epoch, line| {
        text(|out, len, written, required| unsafe {
            sidereon_crinex_stream_epoch_line(stream, epoch, line, out, len, written, required)
        })
    };
    let epochs = (0..info.epoch_count)
        .map(|index| {
            let epoch: SidereonCrinexEpoch =
                value(|out| unsafe { sidereon_crinex_stream_epoch(stream, index, out) });
            let descriptor = line(index, 0);
            assert_eq!(descriptor.len(), epoch.epoch_line_len);
            if epoch.is_event {
                return EpochRecord::Event {
                    descriptor,
                    lines: (0..epoch.event_line_count)
                        .map(|row| line(index, row + 1))
                        .collect(),
                };
            }
            let sats = (0..epoch.satellite_count)
                .map(|row| {
                    let sat: SidereonCrinexSatellite = value(|out| unsafe {
                        sidereon_crinex_stream_satellite(stream, index, row, out)
                    });
                    let values = list(|out, len, written, required| unsafe {
                        sidereon_crinex_stream_values(
                            stream, index, row, out, len, written, required,
                        )
                    });
                    let flags = text(|out, len, written, required| unsafe {
                        sidereon_crinex_stream_flags(
                            stream, index, row, out, len, written, required,
                        )
                    });
                    assert_eq!(
                        (values.len(), flags.len()),
                        (sat.value_count, sat.flags_len)
                    );
                    SatRecord {
                        sv: c_text(&sat.satellite),
                        values: values
                            .iter()
                            .map(|value: &SidereonCrinexValue| {
                                value.has_value.then_some(value.milli)
                            })
                            .collect(),
                        flags,
                    }
                })
                .collect();
            EpochRecord::Obs(CrinexObsEpoch {
                descriptor,
                clock: epoch.has_clock.then_some(epoch.clock),
                picoseconds: epoch.has_picoseconds.then(|| c_text(&epoch.picoseconds)),
                sats,
            })
        })
        .collect();
    ObsStream {
        version: if info.version == SidereonCrinexVersion::V1 as u32 {
            CrinexVersion::V1
        } else {
            CrinexVersion::V3
        },
        header: (0..info.header_line_count)
            .map(|index| {
                text(|out, len, written, required| unsafe {
                    sidereon_crinex_stream_header_line(stream, index, out, len, written, required)
                })
            })
            .collect(),
        epochs,
    }
}

fn written(stream: *const SidereonCrinexStream) -> String {
    text(|out, len, written, required| unsafe {
        sidereon_crinex_stream_to_text(stream, out, len, written, required)
    })
}

/// The stream again, record by record.
fn rebuild(from: &ObsStream) -> *mut SidereonCrinexStream {
    let header = from.header.join("\n");
    let version = match from.version {
        CrinexVersion::V1 => SidereonCrinexVersion::V1,
        CrinexVersion::V3 => SidereonCrinexVersion::V3,
    } as u32;
    let stream = value(|out| unsafe {
        sidereon_crinex_stream_new(version, header.as_ptr(), header.len(), out)
    });
    for epoch in &from.epochs {
        let status = match epoch {
            EpochRecord::Event { descriptor, lines } => {
                let descriptor = CString::new(descriptor.as_str()).unwrap();
                let lines: Vec<_> = lines
                    .iter()
                    .map(|line| CString::new(line.as_str()).unwrap())
                    .collect();
                let list: Vec<_> = lines.iter().map(|line| line.as_ptr()).collect();
                let start = if list.is_empty() {
                    ptr::null()
                } else {
                    list.as_ptr()
                };
                unsafe {
                    sidereon_crinex_stream_push_event(
                        stream,
                        descriptor.as_ptr(),
                        start,
                        list.len(),
                    )
                }
            }
            EpochRecord::Obs(epoch) => push(stream, epoch),
        };
        assert_eq!(status, SidereonStatus::Ok, "{}", message());
    }
    stream
}

fn push(stream: *mut SidereonCrinexStream, epoch: &CrinexObsEpoch) -> SidereonStatus {
    let line = CString::new(epoch.descriptor.as_str()).unwrap();
    let picoseconds = epoch
        .picoseconds
        .as_ref()
        .map(|text| CString::new(text.as_str()).unwrap());
    let parts: Vec<_> = epoch
        .sats
        .iter()
        .map(|sat| {
            (
                CString::new(sat.sv.as_str()).unwrap(),
                CString::new(sat.flags.trim_end()).unwrap(),
                sat.values
                    .iter()
                    .map(|value| SidereonCrinexValue {
                        has_value: value.is_some(),
                        milli: value.unwrap_or(0),
                    })
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let rows: Vec<_> = parts
        .iter()
        .map(|(satellite, flags, values)| SidereonCrinexSatelliteRecord {
            satellite: satellite.as_ptr(),
            values: values.as_ptr(),
            value_count: values.len(),
            flags: if flags.is_empty() {
                ptr::null()
            } else {
                flags.as_ptr()
            },
        })
        .collect();
    unsafe {
        sidereon_crinex_stream_push_epoch(
            stream,
            line.as_ptr(),
            epoch.clock.as_ref().map_or(ptr::null(), ptr::from_ref),
            picoseconds
                .as_ref()
                .map_or(ptr::null(), |text| text.as_ptr()),
            rows.as_ptr(),
            rows.len(),
        )
    }
}

#[test]
fn a_compressed_file_is_read_changed_and_written() {
    let events = sidereon_core::rinex::crinex::encode_crinex(std::str::from_utf8(CLOCKS).unwrap());
    let table = sidereon_core::rinex::crinex::encode_crinex(std::str::from_utf8(TABLE_A7).unwrap());
    for bytes in [
        ESBC_CRX.to_vec(),
        ALGO_CRX.to_vec(),
        events.unwrap().into_bytes(),
        table.unwrap().into_bytes(),
    ] {
        let core = parse_stream(std::str::from_utf8(&bytes).unwrap()).unwrap();
        let stream = parse_crinex(&bytes);
        assert_eq!(read_stream(stream), core);
        assert_eq!(written(stream), encode_stream(&core));
        unsafe { sidereon_crinex_stream_free(stream) };

        let again = rebuild(&core);
        let decode = |text: &str| sidereon_core::rinex::crinex::decode(text).unwrap();
        assert_eq!(
            decode(&written(again)),
            decode(std::str::from_utf8(&bytes).unwrap())
        );
        unsafe { sidereon_crinex_stream_free(again) };
    }
}

#[test]
fn a_compressed_file_refuses_what_it_cannot_hold() {
    let core = parse_stream(std::str::from_utf8(ESBC_CRX).unwrap()).unwrap();
    let stream = rebuild(&ObsStream {
        epochs: core.epochs[..1].to_vec(),
        ..core.clone()
    });
    let before = written(stream);
    let EpochRecord::Obs(good) = &core.epochs[1] else {
        panic!("an observation epoch");
    };
    let refuse = |change: &dyn Fn(&mut CrinexObsEpoch)| {
        let mut epoch = good.clone();
        change(&mut epoch);
        assert_ne!(push(stream, &epoch), SidereonStatus::Ok);
        assert_eq!(written(stream), before);
    };
    refuse(&|epoch| {
        epoch.sats.pop();
    });
    refuse(&|epoch| {
        epoch.sats[0].values.pop();
        epoch.sats[0].flags.clear();
    });
    refuse(&|epoch| epoch.sats[0].sv = "G32".to_owned());
    refuse(&|epoch| epoch.descriptor.truncate(10));
    refuse(&|epoch| epoch.picoseconds = Some("12".to_owned()));
    refuse(&|epoch| epoch.sats[0].flags = "1".repeat(200));
    assert_eq!(push(stream, good), SidereonStatus::Ok);
    let mut line_count = 9;
    let status = unsafe {
        let mut required = 9;
        sidereon_crinex_stream_epoch_line(
            stream,
            0,
            1,
            ptr::null_mut(),
            0,
            &mut line_count,
            &mut required,
        )
    };
    assert_eq!((status, line_count), (SidereonStatus::InvalidArgument, 0));
    unsafe { sidereon_crinex_stream_free(stream) };

    let mut out = ptr::without_provenance_mut(8);
    for (version, header) in [(2, "END OF HEADER"), (3, ""), (3, "no header")] {
        let status =
            unsafe { sidereon_crinex_stream_new(version, header.as_ptr(), header.len(), &mut out) };
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!(out.is_null());
    }
    let status = unsafe { sidereon_crinex_stream_parse(b"text".as_ptr(), 4, &mut out) };
    assert_eq!(status, SidereonStatus::InvalidArgument);
}
