//! NMEA sentences of own values, accumulators with options and the records of an NTRIP
//! sourcetable.

use super::*;
use crate::nmea::*;
use crate::nmea_writers::*;
use crate::ntrip::*;
use crate::ntrip_records::*;
use crate::source_positioning_tests::last_message;
use std::ffi::CString;
use std::mem::MaybeUninit;

fn ok(status: SidereonStatus) {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
}

fn filled<T>(call: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    ok(call(out.as_mut_ptr()));
    unsafe { out.assume_init() }
}

/// The rows of a list: the number of them first, then the rows.
fn list<T>(
    call: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> Result<Vec<T>, SidereonStatus> {
    let (mut written, mut required) = (9, 9);
    let status = call(ptr::null_mut(), 0, &mut written, &mut required);
    if status != SidereonStatus::Ok {
        assert_eq!((written, required), (0, 0));
        return Err(status);
    }
    let mut rows = Vec::with_capacity(required);
    ok(call(
        rows.as_mut_ptr(),
        required,
        &mut written,
        &mut required,
    ));
    unsafe { rows.set_len(written) };
    assert_eq!(written, required);
    Ok(rows)
}

fn text(
    call: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> Result<String, SidereonStatus> {
    list(call).map(|bytes| String::from_utf8(bytes).unwrap())
}

const FIX: SidereonNmeaFix = SidereonNmeaFix {
    has_time: true,
    utc_seconds_of_day: 45_319.0,
    has_position: true,
    latitude_deg: 48.1173,
    longitude_deg: -11.516_666_666_7,
    coordinate_decimals: 4,
    has_satellites_used: true,
    satellites_used: 8,
    has_hdop: true,
    hdop: 0.9,
    has_altitude_msl_m: true,
    altitude_msl_m: 545.4,
    has_geoid_separation_m: true,
    geoid_separation_m: 46.9,
    has_differential_age_s: false,
    differential_age_s: 0.0,
    has_differential_station_id: false,
    differential_station_id: 0,
};

fn gga(fix: SidereonNmeaFix) -> Result<String, SidereonStatus> {
    let fields = SidereonNmeaGgaFields {
        talker: fixed_c_chars("GP"),
        fix,
        has_quality: true,
        quality: 1,
    };
    text(|out, len, written, required| unsafe {
        sidereon_nmea_write_gga_fields(&fields, out, len, written, required)
    })
}

#[test]
fn a_gga_sentence_has_the_altitude_and_the_separation() {
    assert_eq!(
        gga(FIX).unwrap(),
        "$GPGGA,123519.00,4807.0380,N,01131.0000,W,1,08,0.90,545.4,M,46.9,M,,*4B\r\n"
    );
    // A struct of zeros states nothing.
    let nothing = SidereonNmeaGgaFields {
        talker: fixed_c_chars("GN"),
        ..Default::default()
    };
    let line = text(|out, len, written, required| unsafe {
        sidereon_nmea_write_gga_fields(&nothing, out, len, written, required)
    })
    .unwrap();
    assert!(line.starts_with("$GNGGA,,,,,,"), "{line}");
}

#[test]
fn values_out_of_range_are_refused_by_name() {
    type Change = fn(&mut SidereonNmeaFix);
    let changes: [(&str, Change); 9] = [
        ("latitude_deg", |fix| fix.latitude_deg = 91.0),
        ("longitude_deg", |fix| fix.longitude_deg = -180.5),
        ("latitude_deg", |fix| fix.latitude_deg = f64::NAN),
        ("satellites_used", |fix| fix.satellites_used = 100),
        ("hdop", |fix| fix.hdop = -0.1),
        ("altitude_msl_m", |fix| fix.altitude_msl_m = f64::INFINITY),
        ("geoid_separation_m", |fix| {
            fix.geoid_separation_m = f64::NAN
        }),
        ("differential_age_s", |fix| {
            fix.has_differential_age_s = true;
            fix.differential_age_s = -1.0;
        }),
        ("differential_station_id", |fix| {
            fix.has_differential_station_id = true;
            fix.differential_station_id = 10_000;
        }),
    ];
    for (name, change) in changes {
        let mut fix = FIX;
        change(&mut fix);
        assert_eq!(gga(fix), Err(SidereonStatus::InvalidArgument), "{name}");
        assert!(last_message().contains(name), "{}", last_message());
    }
    let mut fix = FIX;
    fix.utc_seconds_of_day = 90_000.0;
    assert_eq!(gga(fix), Err(SidereonStatus::InvalidArgument));
    // A value that is not stated is not read.
    let mut fix = FIX;
    fix.has_position = false;
    fix.latitude_deg = f64::NAN;
    assert!(gga(fix).unwrap().contains(",,,,,1,08,"));
}

#[test]
fn a_gns_sentence_has_its_modes_and_status() {
    let write = |modes: &str, status: u8| {
        let modes = CString::new(modes).unwrap();
        let fields = SidereonNmeaGnsFields {
            talker: fixed_c_chars("GN"),
            fix: FIX,
            mode_indicator: modes.as_ptr(),
            navigational_status: status as c_char,
        };
        text(|out, len, written, required| unsafe {
            sidereon_nmea_write_gns(&fields, out, len, written, required)
        })
    };
    let line = write("AAN", b'S').unwrap();
    assert!(
        line.starts_with("$GNGNS,123519.00,4807.0380,N,01131.0000,W,AAN,08,"),
        "{line}"
    );
    assert!(line.contains(",,,S*"), "{line}");
    assert!(!write("AAN", 0).unwrap().contains(",S*"));
    assert_eq!(write("aan", 0), Err(SidereonStatus::InvalidArgument));
}

#[test]
fn headings_and_rates_of_turn_are_written() {
    type Out = (*mut u8, usize, *mut usize, *mut usize);
    let hdt = |talker: &CStr, has: bool, heading: f64| {
        text(|out, len, written, required| unsafe {
            sidereon_nmea_write_hdt(talker.as_ptr(), has, heading, out, len, written, required)
        })
    };
    assert_eq!(hdt(c"GP", true, 274.07).unwrap(), "$GPHDT,274.07,T*03\r\n");
    assert!(hdt(c"GP", false, f64::NAN)
        .unwrap()
        .starts_with("$GPHDT,,T*"));
    for (talker, heading) in [(c"GP", 361.0), (c"GP", f64::NAN), (c"GPS", 1.0), (c"", 1.0)] {
        assert_eq!(
            hdt(talker, true, heading),
            Err(SidereonStatus::InvalidArgument)
        );
    }
    let ths = |(out, len, written, required): Out, mode: u8| unsafe {
        sidereon_nmea_write_ths(
            c"GN".as_ptr(),
            true,
            244.28,
            mode as c_char,
            out,
            len,
            written,
            required,
        )
    };
    assert_eq!(
        text(|a, b, c, d| ths((a, b, c, d), b'A')).unwrap(),
        "$GNTHS,244.28,A*11\r\n"
    );
    assert_eq!(
        text(|a, b, c, d| ths((a, b, c, d), b',')),
        Err(SidereonStatus::InvalidArgument)
    );
    let rot = |rate: f64, status: u8| {
        text(|out, len, written, required| unsafe {
            sidereon_nmea_write_rot(
                c"AP".as_ptr(),
                true,
                rate,
                status as c_char,
                out,
                len,
                written,
                required,
            )
        })
    };
    assert_eq!(rot(0.013, b'A').unwrap(), "$APROT,0.013,A*35\r\n");
    assert_eq!(rot(f64::NAN, b'A'), Err(SidereonStatus::InvalidArgument));
}

#[test]
fn a_proprietary_sentence_has_its_fields() {
    let fields = [c"00", c"", c"12.5"].map(CStr::as_ptr);
    let write = |address: &CStr, with_checksum| {
        text(|out, len, written, required| unsafe {
            sidereon_nmea_write_proprietary(
                address.as_ptr(),
                fields.as_ptr(),
                fields.len(),
                with_checksum,
                out,
                len,
                written,
                required,
            )
        })
    };
    assert_eq!(write(c"PUBX", false).unwrap(), "$PUBX,00,,12.5\r\n");
    let line = write(c"PUBX", true).unwrap();
    let sum = b"PUBX,00,,12.5".iter().fold(0, |sum, byte| sum ^ byte);
    assert_eq!(line, format!("$PUBX,00,,12.5*{sum:02X}\r\n"));
    assert_eq!(write(c"GPGGA", true), Err(SidereonStatus::InvalidArgument));
}

#[test]
fn an_accumulator_takes_a_date_and_a_limit() {
    let mut options: SidereonNmeaAccumulatorOptions =
        filled(|out| unsafe { sidereon_nmea_accumulator_options_init(out) });
    assert!(!options.has_date);
    options.max_sentences_per_epoch = 16;
    let line = gga(FIX).unwrap().repeat(20);
    let count = |accumulator| unsafe {
        let summary: SidereonNmeaChunkSummary = filled(|out| {
            sidereon_nmea_accumulator_push(accumulator, line.as_ptr(), line.len(), out)
        });
        sidereon_nmea_accumulator_free(accumulator);
        (summary.sentence_count, summary.completed_epoch_count)
    };
    let limited =
        filled(|out| unsafe { sidereon_nmea_accumulator_new_with_options(&options, out) });
    let plain = filled(|out| unsafe { sidereon_nmea_accumulator_new(out) });
    assert_eq!(count(limited), (20, 1));
    assert_eq!(count(plain), (20, 0));

    let mut out = ptr::null_mut();
    let mut create = |options: &SidereonNmeaAccumulatorOptions| unsafe {
        let status = sidereon_nmea_accumulator_new_with_options(options, &mut out);
        sidereon_nmea_accumulator_free(out);
        status
    };
    options.has_date = true;
    (options.year, options.month, options.day) = (2020, 2, 29);
    assert_eq!(create(&options), SidereonStatus::Ok);
    options.year = 2021;
    assert_eq!(create(&options), SidereonStatus::InvalidArgument);
    options.has_date = false;
    options.max_sentences_per_epoch = 0;
    assert_eq!(create(&options), SidereonStatus::InvalidArgument);
}

const TABLE: &str = "STR;MOUNT;ID;RTCM 3;1004(1);2;GPS;NET;USA;40.1;-105.2;1;0;gen;none;B;N;9600;misc\r\nCAS;caster.example.test;2101;Caster;Op;0;USA;40.0;-105.0;backup.example.test;;cas;misc\r\nNET;NET;Op;D;Y;https://net;https://str;https://reg;net misc\r\nXYZ;one;;three\r\nENDSOURCETABLE\r\n";

fn chars(field: &[c_char]) -> String {
    unsafe { CStr::from_ptr(field.as_ptr()) }
        .to_str()
        .unwrap()
        .to_owned()
}

#[test]
fn every_record_of_a_sourcetable_is_readable() {
    let table =
        filled(|out| unsafe { sidereon_ntrip_sourcetable_parse(TABLE.as_ptr(), TABLE.len(), out) });
    let kinds = list(|out, len, written, required| unsafe {
        sidereon_ntrip_sourcetable_record_kinds(table, out, len, written, required)
    })
    .unwrap();
    use SidereonNtripRecordKind::{Caster, Network, Other, Stream};
    assert_eq!(kinds, [Stream, Caster, Network, Other]);

    let casters = list(|out, len, written, required| unsafe {
        sidereon_ntrip_sourcetable_casters(table, out, len, written, required)
    })
    .unwrap();
    let [caster] = casters.as_slice() else {
        panic!("{} casters", casters.len())
    };
    assert_eq!(caster.record_index, 1);
    assert_eq!(chars(&caster.host), "caster.example.test");
    assert_eq!((caster.has_port, caster.port), (true, 2101));
    assert_eq!(chars(&caster.operator_name), "Op");
    assert_eq!((caster.has_lat_deg, caster.lat_deg), (true, 40.0));
    assert_eq!((caster.has_lon_deg, caster.lon_deg), (true, -105.0));
    assert_eq!(chars(&caster.fallback_host), "backup.example.test");
    assert!(!caster.has_fallback_port);
    assert_eq!(chars(&caster.misc), "cas;misc");

    let networks = list(|out, len, written, required| unsafe {
        sidereon_ntrip_sourcetable_networks(table, out, len, written, required)
    })
    .unwrap();
    let [network] = networks.as_slice() else {
        panic!("{} networks", networks.len())
    };
    assert_eq!(network.record_index, 2);
    assert_eq!(chars(&network.identifier), "NET");
    assert_eq!((network.has_fee, network.fee), (true, true));
    assert_eq!(chars(&network.web_reg), "https://reg");
    assert_eq!(chars(&network.misc), "net misc");

    for (index, line) in TABLE.lines().take(4).enumerate() {
        let count: usize = filled(|out| unsafe {
            sidereon_ntrip_sourcetable_record_field_count(table, index, out)
        });
        let fields: Vec<_> = (0..count)
            .map(|field| {
                text(|out, len, written, required| unsafe {
                    sidereon_ntrip_sourcetable_record_field(
                        table, index, field, out, len, written, required,
                    )
                })
                .unwrap()
            })
            .collect();
        // Numbers are written in their shortest form.
        let line = line.replace(";40.0;-105.0;", ";40;-105;");
        assert_eq!(fields.join(";"), line);
    }
    for (index, field) in [(4, 0), (3, 4)] {
        assert_eq!(
            text(|out, len, written, required| unsafe {
                sidereon_ntrip_sourcetable_record_field(
                    table, index, field, out, len, written, required,
                )
            }),
            Err(SidereonStatus::InvalidArgument)
        );
    }
    unsafe { sidereon_ntrip_sourcetable_free(table) };
}

#[test]
fn the_position_message_of_a_client_is_that_of_the_engine() {
    let mut position: SidereonNtripGgaPosition =
        filled(|out| unsafe { sidereon_ntrip_gga_position_init(out) });
    (position.lat_deg, position.lon_deg, position.height_m) = (40.1, -105.2, 1_600.0);
    let mut expected = sidereon_core::ntrip::GgaPosition::default();
    (expected.lat_deg, expected.lon_deg, expected.height_m) = (40.1, -105.2, 1_600.0);
    let write = |position: &SidereonNtripGgaPosition, second| {
        text(|out, len, written, required| unsafe {
            sidereon_ntrip_format_gga(position, second, out, len, written, required)
        })
    };
    assert_eq!(
        write(&position, 45_319.0).unwrap(),
        String::from_utf8(sidereon_core::ntrip::format_gga(&expected, 45_319.0).unwrap()).unwrap()
    );
    position.lat_deg = 95.0;
    assert_eq!(
        write(&position, 45_319.0),
        Err(SidereonStatus::InvalidArgument)
    );
}
