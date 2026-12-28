//! Whole navigation files against the engine: every part read, a file built from its
//! parts, and the values that a file cannot hold.

use super::*;
use crate::rinex_nav_file::*;
use sidereon_core::rinex::nav::{encode_nav_file, parse_nav_file, NavFile, NavItem};
use std::ffi::CString;
use std::mem::MaybeUninit;

fn fixture(name: &str) -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(root.join("tests/fixtures").join(name)).unwrap()
}

/// A value of a navigation record: 12 digits after the point, 19 columns.
fn field(value: f64) -> String {
    let text = format!("{value:.12e}");
    let (mantissa, exponent) = text.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    let sign = if exponent < 0 { '-' } else { '+' };
    format!("{:>19}", format!("{mantissa}e{sign}{:02}", exponent.abs()))
}

fn row(values: &[f64]) -> String {
    let fields: String = values.iter().map(|&value| field(value)).collect();
    format!("    {fields}\n")
}

/// A RINEX 4 file with one record or frame of each kind, a block that does not read,
/// a frame with one line too many and a line that belongs to nothing.
pub(crate) fn mixed_text() -> String {
    let header = |content: &str, label: &str| format!("{content:<60}{label}\n");
    let mut text = header(
        "     4.02           NAVIGATION DATA     M",
        "RINEX VERSION / TYPE",
    );
    text += &header(
        "maker               agency              20260630 025403 UTC",
        "PGM / RUN BY / DATE",
    );
    text += &header("first comment", "COMMENT");
    text += &header("https://doi.org/10.1/one", "DOI");
    text += &header(
        "GPSA   7.4506e-09 -1.4901e-08 -5.9605e-08  1.1921e-07 A G05",
        "IONOSPHERIC CORR",
    );
    text += &header(
        "GPSB   9.0112e+04 -6.5536e+04 -1.3107e+05  4.5875e+05 A G05",
        "IONOSPHERIC CORR",
    );
    text += &header(
        "GAL    6.6250e+01 -1.6406e-01 -2.4719e-03",
        "IONOSPHERIC CORR",
    );
    text += &header(
        "GPUT -3.7252902985e-09-1.065814104e-14  61440 2139 G10   1",
        "TIME SYSTEM CORR",
    );
    text += &header("    18    18  1929     7", "LEAP SECONDS");
    text += &header("", "END OF HEADER");
    let body = fixture("nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx");
    let frames: Vec<&str> = body.split("> EPH ").collect();
    text += &format!("> EPH {}> EPH {}", frames[1], frames[2]);
    text += "> EPH R05 FDMA\nR05 2026 06 29 00 15 00";
    text += &[1.5e-5, 9.0e-13, 86430.0].map(field).concat();
    text.push('\n');
    text += &row(&[1.1e4, 2.1, 1.0e-9, 0.0]);
    text += &row(&[-1.2e4, -1.1, 0.0, 1.0]);
    text += &row(&[1.9e4, 0.4, -2.0e-9, 1.0]);
    text += &row(&[179.0, 1.0e-9, 2.0, 1.0]);
    text += "> EPH S20 SBAS\nS20 2026 06 29 00 02 24";
    text += &[2.0e-8, 1.0e-12, 86450.0].map(field).concat();
    text.push('\n');
    text += &row(&[-2.4e4, 1.0e-4, 1.0e-8, 0.0]);
    text += &row(&[3.3e4, -2.0e-4, 0.0, 4.0]);
    text += &row(&[12.0, 3.0e-4, -1.0e-8, 77.0]);
    let modern = fixture("rinex_nav_modern/navic.rnx");
    text += &modern[modern.find("> EPH").unwrap()..];
    text += "> STO G01 LNAV\n";
    text += &format!(
        "    2026 06 29 01 00 00 {:<18} {:<18} {:<18}\n",
        "GPUT", "", "UTC(USNO)"
    );
    text += &row(&[86418.0, 9.3e-10, 1.7e-15, 0.0]);
    text += "> EOP G01 CNVX\n    2026 06 29 02 00 00";
    text += &[0.1, 2.0e-3, 0.0].map(field).concat();
    text += &format!("\n{:23}", "");
    text += &[0.4, -1.0e-3].map(field).concat();
    text.push('\n');
    text += &row(&[86418.0, 0.05, -4.0e-4, 0.0]);
    text += "> ION G01 LNAV\n    2026 06 29 03 00 00";
    text += &[1.0e-8, 1.4e-8, -5.9e-8].map(field).concat();
    text.push('\n');
    text += &row(&[-1.1e-7, 8.8e4, 1.6e4, -1.9e5]);
    text += &row(&[-6.5e4]);
    text += "> ION E11 IFNV\n    2026 06 29 03 00 00";
    text += &[40.0, 0.1, 0.02].map(field).concat();
    text.push('\n');
    text += &row(&[0.0]);
    text += "> ION C20 CNVX\n    2026 06 29 03 00 00";
    text += &[10.0, 1.0, 2.0].map(field).concat();
    text.push('\n');
    text += &row(&[3.0, 4.0, 5.0, 6.0]);
    text += &row(&[7.0, 8.0]);
    text += &row(&[1.0]);
    text += "> EPH G09 LNAV\nG09 2026 06 29 02 00 00 not a number\n";
    text
}

unsafe fn last() -> String {
    let mut buffer = [0 as c_char; 512];
    let _ = sidereon_last_error_message(buffer.as_mut_ptr(), buffer.len());
    std::ffi::CStr::from_ptr(buffer.as_ptr())
        .to_string_lossy()
        .into_owned()
}

unsafe fn parse(text: &str) -> *mut SidereonRinexNavFile {
    let mut file = ptr::null_mut();
    assert_eq!(
        sidereon_rinex_nav_file_parse(text.as_ptr(), text.len(), &mut file),
        SidereonStatus::Ok,
        "{}",
        last()
    );
    file
}

unsafe fn bytes(read: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus) -> String {
    let (mut written, mut required) = (9, 9);
    assert_eq!(
        read(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok,
        "{}",
        last()
    );
    assert_eq!(written, 0);
    let mut out = vec![0; required];
    assert_eq!(
        read(out.as_mut_ptr(), out.len(), &mut written, &mut required),
        SidereonStatus::Ok
    );
    assert_eq!(written, required);
    String::from_utf8(out).unwrap()
}

unsafe fn encoded(file: *const SidereonRinexNavFile) -> String {
    bytes(|out, len, written, required| {
        sidereon_rinex_nav_file_encode(file, out, len, written, required)
    })
}

unsafe fn entry(file: *const SidereonRinexNavFile, index: usize) -> SidereonRinexNavEntry {
    let mut out = MaybeUninit::uninit();
    assert_eq!(
        sidereon_rinex_nav_file_entry(file, index, out.as_mut_ptr()),
        SidereonStatus::Ok
    );
    out.assume_init()
}

unsafe fn entry_text(
    file: *const SidereonRinexNavFile,
    index: usize,
    kind: SidereonRinexNavEntryText,
) -> Option<String> {
    let mut present = false;
    let present_at: *mut bool = &mut present;
    let text = bytes(|out, len, written, required| {
        sidereon_rinex_nav_file_entry_text(
            file,
            index,
            kind as u32,
            present_at,
            out,
            len,
            written,
            required,
        )
    });
    present.then_some(text)
}

unsafe fn header_texts(
    file: *const SidereonRinexNavFile,
    kind: SidereonRinexNavHeaderText,
) -> Vec<String> {
    let mut count = 9;
    assert_eq!(
        sidereon_rinex_nav_file_header_text_count(file, kind as u32, &mut count),
        SidereonStatus::Ok
    );
    (0..count)
        .map(|index| {
            bytes(|out, len, written, required| {
                sidereon_rinex_nav_file_header_text(
                    file,
                    kind as u32,
                    index,
                    out,
                    len,
                    written,
                    required,
                )
            })
        })
        .collect()
}

unsafe fn header(file: *const SidereonRinexNavFile) -> SidereonRinexNavHeader {
    let mut out = MaybeUninit::uninit();
    assert_eq!(
        sidereon_rinex_nav_file_header(file, out.as_mut_ptr()),
        SidereonStatus::Ok
    );
    out.assume_init()
}

unsafe fn new_file(major: u8, minor: u8) -> *mut SidereonRinexNavFile {
    let mut file = ptr::null_mut();
    assert_eq!(
        sidereon_rinex_nav_file_new(major, minor, &mut file),
        SidereonStatus::Ok,
        "{}",
        last()
    );
    file
}

/// Copy every entry of `from` into `to` by its values, not its text.
unsafe fn push_values(to: *mut SidereonRinexNavFile, from: *const SidereonRinexNavFile) -> usize {
    use SidereonRinexNavItem as Item;
    macro_rules! copy {
        ($read:ident, $push:ident, $index:expr) => {{
            let mut out = MaybeUninit::uninit();
            assert_eq!($read(from, $index, out.as_mut_ptr()), SidereonStatus::Ok);
            assert_eq!($push(to, out.as_ptr()), SidereonStatus::Ok, "{}", last());
            1
        }};
    }
    let mut count = 0;
    assert_eq!(
        sidereon_rinex_nav_file_entry_count(from, &mut count),
        SidereonStatus::Ok
    );
    (0..count)
        .map(|index| match entry(from, index).item {
            item if item == Item::BroadcastRecord as u32 => copy!(
                sidereon_rinex_nav_file_broadcast_record,
                sidereon_rinex_nav_file_push_broadcast_record,
                index
            ),
            item if item == Item::GlonassRecord as u32 => copy!(
                sidereon_rinex_nav_file_glonass_record,
                sidereon_rinex_nav_file_push_glonass_record,
                index
            ),
            item if item == Item::SbasRecord as u32 => copy!(
                sidereon_rinex_nav_file_sbas_record,
                sidereon_rinex_nav_file_push_sbas_record,
                index
            ),
            item if item == Item::ModernRecord as u32 => copy!(
                sidereon_rinex_nav_file_modern_record,
                sidereon_rinex_nav_file_push_modern_record,
                index
            ),
            item if item == Item::SystemTimeOffset as u32 => copy!(
                sidereon_rinex_nav_file_system_time_offset,
                sidereon_rinex_nav_file_push_system_time_offset,
                index
            ),
            item if item == Item::EarthOrientation as u32 => copy!(
                sidereon_rinex_nav_file_earth_orientation,
                sidereon_rinex_nav_file_push_earth_orientation,
                index
            ),
            item if item == Item::IonosphereFrame as u32 => copy!(
                sidereon_rinex_nav_file_ionosphere_frame,
                sidereon_rinex_nav_file_push_ionosphere_frame,
                index
            ),
            item if item == Item::NavicNequick as u32 => copy!(
                sidereon_rinex_nav_file_navic_nequick,
                sidereon_rinex_nav_file_push_navic_nequick,
                index
            ),
            _ => 0,
        })
        .sum()
}

/// The values of the entries, without their text and lines.
fn values(file: &NavFile) -> Vec<NavItem> {
    file.entries
        .iter()
        .filter(|entry| !matches!(entry.item, NavItem::Undecoded(_)))
        .map(|entry| entry.item.clone())
        .collect()
}

#[test]
fn a_file_that_is_not_changed_comes_back_byte_for_byte() {
    for name in [
        "nav/BRD400DLR_S_20261800000_01H_MN_trim.rnx",
        "nav/BRDC00GOP_R_20210010000_01D_MN.rnx",
        "nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx",
        "nav/ESBC00DNK_R_20201770000_01D_MN.rnx",
        "rinex_nav_modern/beidou.rnx",
        "rinex_nav_modern/navic.rnx",
        "rinex_nav_modern/station.rnx",
    ] {
        let text = fixture(name);
        unsafe {
            let file = parse(&text);
            assert!(encoded(file) == text, "{name}");
            // Setting the header to what it is changes nothing.
            let same = header(file);
            assert_eq!(
                sidereon_rinex_nav_file_set_header(file, &same),
                SidereonStatus::Ok,
                "{name}: {}",
                last()
            );
            assert!(encoded(file) == text, "{name}");
            sidereon_rinex_nav_file_free(file);
        }
    }
    let text = mixed_text().replace('\n', "\r\n");
    let text = text.trim_end();
    unsafe {
        let file = parse(text);
        let header = header(file);
        assert!(header.crlf && !header.final_newline);
        assert!(encoded(file) == text);
        sidereon_rinex_nav_file_free(file);
    }
}

#[test]
fn every_part_of_a_file_is_read() {
    use SidereonRinexNavEntryText as Text;
    use SidereonRinexNavItem as Item;
    let text = mixed_text();
    let engine = parse_nav_file(&text).unwrap();
    unsafe {
        let file = parse(&text);
        let items: Vec<u32> = (0..engine.entries.len())
            .map(|index| entry(file, index).item)
            .collect();
        let expected = [
            Item::BroadcastRecord,
            Item::BroadcastRecord,
            Item::GlonassRecord,
            Item::SbasRecord,
            Item::ModernRecord,
            Item::SystemTimeOffset,
            Item::EarthOrientation,
            Item::IonosphereFrame,
            Item::IonosphereFrame,
            Item::IonosphereFrame,
            Item::Malformed,
        ]
        .map(|item| item as u32);
        assert_eq!(items, expected);

        for (index, held) in engine.entries.iter().enumerate() {
            let read = entry(file, index);
            assert_eq!(read.line, held.line);
            assert_eq!(read.departure_count, held.departures.len());
            assert!(read.has_system);
            let lines = entry_text(file, index, Text::Lines).unwrap();
            assert_eq!(
                lines.lines().map(str::to_string).collect::<Vec<_>>(),
                held.text
            );
        }
        assert_eq!(entry(file, 3).system, SidereonGnssSystem::Sbas as u32);
        assert_eq!(entry_text(file, 3, Text::Satellite).unwrap(), "S20");
        assert_eq!(entry_text(file, 3, Text::MessageToken), None);
        assert_eq!(entry_text(file, 4, Text::MessageToken).unwrap(), "L1NV");
        assert_eq!(entry_text(file, 5, Text::MessageToken).unwrap(), "LNAV");
        assert_eq!(entry_text(file, 5, Text::Error), None);
        let malformed = entry(file, 10);
        assert_eq!(
            malformed.error_kind,
            SidereonNavParseErrorKind::TruncatedRecord as u32
        );
        assert!(entry_text(file, 10, Text::Error).unwrap().contains("G09"));

        // The frame with one line too many.
        let (mut header_count, mut count) = (9, 9);
        assert_eq!(
            sidereon_rinex_nav_file_departure_count(file, &mut header_count, &mut count),
            SidereonStatus::Ok
        );
        assert_eq!((header_count, count), (0, engine.departures().len()));
        assert_eq!(count, 1);
        let mut departure = MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_departure(file, 0, departure.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let departure = departure.assume_init();
        assert_eq!(departure.line, engine.departures()[0].line);
        assert_eq!(
            departure.kind,
            SidereonNavParseErrorKind::ExtraRecordLines as u32
        );
        assert_eq!(c_char_to_u8(departure.satellite.bytes[0]), b'C');
        let message = bytes(|out, len, written, required| {
            sidereon_rinex_nav_file_departure_message(file, 0, out, len, written, required)
        });
        assert_eq!(message, engine.departures()[0].error.to_string());

        let mut frame = MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_ionosphere_frame(file, 7, frame.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let frame: SidereonRinexNavIonosphereFrame = frame.assume_init();
        assert_eq!(
            frame.model,
            SidereonRinexNavIonosphereModel::Klobuchar as u32
        );
        assert!(frame.has_value[7] && !frame.has_value[8]);
        assert_eq!(frame.values[7], -6.5e4);
        let mut orientation = MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_earth_orientation(file, 6, orientation.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let orientation: SidereonRinexNavEarthOrientation = orientation.assume_init();
        assert_eq!(orientation.has_yp, [true, true, false]);
        assert_eq!(orientation.yp_arcsec, [0.4, -1.0e-3, 0.0]);
        assert_eq!(orientation.dut1_s[0], 0.05);

        // Another item and another place are refused, and the output is empty.
        let mut record = MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_sbas_record(file, 0, record.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        assert!(last().contains("entry 0 is no SBAS record"));
        assert_eq!(record.assume_init().pos_m, [0.0; 3]);
        assert_eq!(
            sidereon_rinex_nav_file_sbas_record(file, 11, record.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        sidereon_rinex_nav_file_free(file);
    }
}

#[test]
fn a_file_built_from_values_reads_as_the_values() {
    let text = mixed_text();
    let engine = parse_nav_file(&text).unwrap();
    unsafe {
        let file = parse(&text);
        let built = new_file(4, 2);
        assert_eq!(push_values(built, file), 10);
        assert_eq!(values(&(*built).inner), values(&engine));
        let written = encoded(built);
        assert_eq!(written, encode_nav_file(&(*built).inner).unwrap());
        let back = parse_nav_file(&written).unwrap();
        assert_eq!(values(&back), values(&engine));
        assert_eq!(back.modern_ephemerides().count(), 1);
        assert!(back.departures().is_empty());
        assert_eq!(entry_text(built, 0, SidereonRinexNavEntryText::Lines), None);

        // A block that is kept as text is copied with its text, and an entry is taken
        // out again.
        assert_eq!(
            sidereon_rinex_nav_file_push_copy(built, file, 10),
            SidereonStatus::Ok,
            "{}",
            last()
        );
        assert_eq!(
            entry_text(built, 10, SidereonRinexNavEntryText::Lines),
            entry_text(file, 10, SidereonRinexNavEntryText::Lines)
        );
        assert_eq!(
            sidereon_rinex_nav_file_push_copy(built, built, 0),
            SidereonStatus::Ok
        );
        assert_eq!((&(*built).inner.entries)[11].item, engine.entries[0].item);
        assert_eq!(
            sidereon_rinex_nav_file_remove_entry(built, 0),
            SidereonStatus::Ok
        );
        assert_eq!((*built).inner.entries.len(), 11);
        assert_eq!((&(*built).inner.entries)[0].item, engine.entries[1].item);
        assert_eq!(
            sidereon_rinex_nav_file_remove_entry(built, 11),
            SidereonStatus::InvalidArgument
        );
        sidereon_rinex_nav_file_free(built);
        sidereon_rinex_nav_file_free(file);
    }
}

#[test]
fn records_of_a_version_3_file_make_a_version_3_file() {
    let text = fixture("nav/BRDC00GOP_R_20210010000_01D_MN.rnx");
    let engine = parse_nav_file(&text).unwrap();
    unsafe {
        let file = parse(&text);
        let built = new_file(3, 4);
        assert_eq!(push_values(built, file), engine.entries.len());
        let back = parse_nav_file(&encoded(built)).unwrap();
        assert_eq!(values(&back), values(&engine));
        sidereon_rinex_nav_file_free(built);

        // What version 3 has no place for.
        let mixed = parse(&mixed_text());
        let version_3 = new_file(3, 4);
        for index in [1, 5, 7] {
            assert_eq!(
                sidereon_rinex_nav_file_push_copy(version_3, mixed, index),
                SidereonStatus::InvalidArgument,
                "{index}"
            );
        }
        assert!((*version_3).inner.entries.is_empty());
        sidereon_rinex_nav_file_free(version_3);
        sidereon_rinex_nav_file_free(mixed);
        sidereon_rinex_nav_file_free(file);
    }
}

#[test]
fn a_frame_that_would_not_read_again_is_refused() {
    unsafe {
        let mixed = parse(&mixed_text());
        let built = new_file(4, 2);
        let mut frame = MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_ionosphere_frame(mixed, 8, frame.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let good: SidereonRinexNavIonosphereFrame = frame.assume_init();
        let refuse = |change: &dyn Fn(&mut SidereonRinexNavIonosphereFrame), message: &str| {
            let mut bad = good;
            change(&mut bad);
            assert_ne!(
                sidereon_rinex_nav_file_push_ionosphere_frame(built, &bad),
                SidereonStatus::Ok,
                "{message}"
            );
            assert!(last().contains(message), "{message}: {}", last());
        };
        refuse(
            &|frame| frame.model = SidereonRinexNavIonosphereModel::Bdgim as u32,
            "the model needs frame.values[4]",
        );
        refuse(&|frame| frame.model = 3, "unknown ionosphere model 3");
        refuse(&|frame| frame.has_value[1] = false, "frame.values[1]");
        refuse(&|frame| frame.has_value[6] = true, "values is stated");
        refuse(
            &|frame| frame.message_token = fixed_c_chars("LNAV"),
            "navigation file cannot be written",
        );
        refuse(
            &|frame| frame.transmission_epoch.month = 13,
            "frame.transmission_epoch is no date and time",
        );
        refuse(&|frame| frame.values[0] = f64::NAN, "values");
        refuse(
            &|frame| frame.system = SidereonGnssSystem::Gps as u32,
            "frame.system is not the system of",
        );
        refuse(
            &|frame| frame.satellite.bytes[0] = b'?' as c_char,
            "invalid satellite token",
        );
        assert!((*built).inner.entries.is_empty());

        // The epoch of a time offset is written in whole seconds.
        let mut offset = MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_system_time_offset(mixed, 5, offset.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut offset: SidereonRinexNavSystemTimeOffset = offset.assume_init();
        offset.reference_epoch.second = 0.25;
        assert_eq!(
            sidereon_rinex_nav_file_push_system_time_offset(built, &offset),
            SidereonStatus::InvalidArgument
        );

        let mut sbas = MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_sbas_record(mixed, 3, sbas.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let mut sbas: SidereonSbasRecord = sbas.assume_init();
        sbas.sat_id = satellite_token_from_text("G20");
        assert_eq!(
            sidereon_rinex_nav_file_push_sbas_record(built, &sbas),
            SidereonStatus::InvalidArgument
        );
        assert!(last().contains("G20 is no SBAS satellite"));
        assert_eq!(
            sidereon_rinex_nav_file_push_sbas_record(built, ptr::null()),
            SidereonStatus::NullPointer
        );
        sidereon_rinex_nav_file_free(built);
        sidereon_rinex_nav_file_free(mixed);
    }
}

unsafe fn iono_rows(file: *const SidereonRinexNavFile) -> Vec<SidereonRinexNavIonoRow> {
    let (mut written, mut required) = (0, 0);
    assert_eq!(
        sidereon_rinex_nav_file_iono_rows(file, ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok
    );
    let mut rows = Vec::with_capacity(required);
    assert_eq!(
        sidereon_rinex_nav_file_iono_rows(
            file,
            rows.as_mut_ptr(),
            required,
            &mut written,
            &mut required
        ),
        SidereonStatus::Ok
    );
    rows.set_len(written);
    rows
}

unsafe fn corrections(
    file: *const SidereonRinexNavFile,
) -> Vec<SidereonRinexNavTimeSystemCorrection> {
    let (mut written, mut required) = (0, 0);
    let mut rows = Vec::with_capacity(32);
    assert_eq!(
        sidereon_rinex_nav_file_time_system_corrections(
            file,
            rows.as_mut_ptr(),
            32,
            &mut written,
            &mut required
        ),
        SidereonStatus::Ok
    );
    rows.set_len(written);
    rows
}

#[test]
fn a_header_is_built_from_its_parts() {
    use SidereonRinexNavHeaderText as Text;
    let texts = [
        mixed_text(),
        fixture("nav/BRDC00GOP_R_20210010000_01D_MN.rnx"),
        fixture("nav/ESBC00DNK_R_20201770000_01D_MN.rnx"),
    ];
    for text in &texts {
        let engine = parse_nav_file(text).unwrap().header;
        unsafe {
            let file = parse(text);
            let stated = header(file);
            let built = new_file(stated.version_major, stated.version_minor);
            assert_eq!(
                sidereon_rinex_nav_file_set_header(built, &stated),
                SidereonStatus::Ok,
                "{}",
                last()
            );
            // The sets alone make rows of their own.
            let from_sets = parse_nav_file(&encoded(built)).unwrap().header;
            assert_eq!(from_sets.iono, engine.iono);
            assert_eq!(from_sets.leap_seconds, engine.leap_seconds);
            assert_eq!(from_sets.file_type, engine.file_type);

            let rows = iono_rows(file);
            assert_eq!(rows.len(), engine.iono_rows.len());
            assert_eq!(
                sidereon_rinex_nav_file_set_iono_rows(built, rows.as_ptr(), rows.len()),
                SidereonStatus::Ok,
                "{}",
                last()
            );
            assert_eq!((*built).inner.header.iono, engine.iono);
            let stated = corrections(file);
            assert_eq!(
                sidereon_rinex_nav_file_set_time_system_corrections(
                    built,
                    stated.as_ptr(),
                    stated.len()
                ),
                SidereonStatus::Ok,
                "{}",
                last()
            );
            for kind in [Text::Comment, Text::OtherRecord] {
                let held: Vec<CString> = header_texts(file, kind)
                    .into_iter()
                    .map(|text| CString::new(text).unwrap())
                    .collect();
                let pointers: Vec<_> = held.iter().map(|text| text.as_ptr()).collect();
                let list = if pointers.is_empty() {
                    ptr::null()
                } else {
                    pointers.as_ptr()
                };
                assert_eq!(
                    sidereon_rinex_nav_file_set_header_texts(
                        built,
                        kind as u32,
                        list,
                        pointers.len()
                    ),
                    SidereonStatus::Ok,
                    "{}",
                    last()
                );
            }
            let program = [Text::Program, Text::RunBy, Text::Date]
                .map(|kind| CString::new(header_texts(file, kind).remove(0)).unwrap());
            assert_eq!(
                sidereon_rinex_nav_file_set_program(
                    built,
                    program[0].as_ptr(),
                    program[1].as_ptr(),
                    program[2].as_ptr()
                ),
                SidereonStatus::Ok
            );
            let back = parse_nav_file(&encoded(built)).unwrap().header;
            assert_eq!(back.iono_rows, engine.iono_rows);
            assert_eq!(back.iono, engine.iono);
            assert_eq!(back.time_system_corrections, engine.time_system_corrections);
            assert_eq!(back.program, engine.program);
            assert_eq!(back.comments, engine.comments);
            assert_eq!(back.other_records, engine.other_records);
            assert_eq!(header_texts(file, Text::Line), engine.text);
            assert!(header_texts(built, Text::Line).is_empty());
            sidereon_rinex_nav_file_free(built);
            sidereon_rinex_nav_file_free(file);
        }
    }
}

#[test]
fn a_header_refuses_what_it_has_no_room_for() {
    use SidereonRinexNavHeaderText as Text;
    unsafe {
        let text = mixed_text();
        let file = parse(&text);
        let good = header(file);
        assert_eq!(good.file_type, u32::from('N'));
        assert_eq!(good.satellite_system, u32::from('M'));
        assert_eq!(good.leap_seconds.week, 1929);
        let refuse = |change: &dyn Fn(&mut SidereonRinexNavHeader), message: &str| {
            let mut bad = good;
            change(&mut bad);
            assert_eq!(
                sidereon_rinex_nav_file_set_header(file, &bad),
                SidereonStatus::InvalidArgument,
                "{message}"
            );
            assert!(last().contains(message), "{message}: {}", last());
        };
        refuse(&|header| header.version_major = 5, "version");
        refuse(
            &|header| header.file_type = 0,
            "header.file_type is required",
        );
        refuse(&|header| header.file_type = u32::from('G'), "");
        refuse(
            &|header| header.satellite_system = 0x416,
            "no printable ASCII character",
        );
        refuse(
            &|header| header.leap_seconds.current = 12_345_678,
            "header leap_seconds",
        );
        refuse(
            &|header| header.iono.has_beidou_bdgim = true,
            "header iono.beidou_bdgim",
        );
        refuse(
            &|header| {
                header.iono.galileo.present = false;
                header.iono.has_galileo_disturbance_flags = true;
            },
            "disturbance flags without",
        );
        let list = |kind: Text, text: &str| {
            let text = CString::new(text).unwrap();
            let pointers = [text.as_ptr()];
            sidereon_rinex_nav_file_set_header_texts(file, kind as u32, pointers.as_ptr(), 1)
        };
        assert_eq!(
            list(Text::Comment, &"x".repeat(61)),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            list(Text::Comment, "two\nlines"),
            SidereonStatus::InvalidArgument
        );
        // A record of the header with a field of its own is no other record.
        assert_eq!(
            list(Text::OtherRecord, &format!("{:<60}LEAP SECONDS", "    18")),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(list(Text::Line, "x"), SidereonStatus::InvalidArgument);
        assert_eq!(
            sidereon_rinex_nav_file_set_header_texts(
                file,
                Text::Comment as u32,
                [ptr::null()].as_ptr(),
                0
            ),
            SidereonStatus::InvalidArgument
        );
        let long = CString::new("x".repeat(21)).unwrap();
        assert_eq!(
            sidereon_rinex_nav_file_set_program(file, long.as_ptr(), long.as_ptr(), long.as_ptr()),
            SidereonStatus::InvalidArgument
        );
        let mut rows = iono_rows(file);
        assert_eq!(rows[0].time_mark, u32::from('A'));
        rows[0].label = fixed_c_chars("GPSAX");
        assert_eq!(
            sidereon_rinex_nav_file_set_iono_rows(file, rows.as_ptr(), rows.len()),
            SidereonStatus::InvalidArgument
        );
        let mut stated = corrections(file);
        stated[0].reference_time_s = 0.123_456_789;
        assert_eq!(
            sidereon_rinex_nav_file_set_time_system_corrections(file, stated.as_ptr(), 1),
            SidereonStatus::InvalidArgument
        );
        // Nothing of all this changed the file.
        assert!(encoded(file) == text);

        assert_eq!(
            sidereon_rinex_nav_file_set_program(file, ptr::null(), ptr::null(), ptr::null()),
            SidereonStatus::Ok
        );
        assert_eq!(
            sidereon_rinex_nav_file_set_header_texts(file, Text::Comment as u32, ptr::null(), 0),
            SidereonStatus::Ok
        );
        assert!(header_texts(file, Text::Program).is_empty());
        let written = encoded(file);
        assert!(!written.contains("COMMENT") && !written.contains("PGM / RUN BY"));
        sidereon_rinex_nav_file_free(file);

        let mut none = ptr::null_mut();
        assert_eq!(
            sidereon_rinex_nav_file_new(5, 0, &mut none),
            SidereonStatus::InvalidArgument
        );
        assert!(none.is_null());
        let text = "no navigation file";
        assert_eq!(
            sidereon_rinex_nav_file_parse(text.as_ptr(), text.len(), &mut none),
            SidereonStatus::InvalidArgument
        );
        assert!(none.is_null());
    }
}

/// The first record of `system` in a navigation file.
unsafe fn first_record<T>(
    name: &str,
    system: SidereonGnssSystem,
    read: unsafe extern "C" fn(*const SidereonRinexNavFile, usize, *mut T) -> SidereonStatus,
) -> T {
    let file = parse(&fixture(name));
    let index = (0..(*file).inner.entries.len())
        .find(|&index| {
            let row = entry(file, index);
            row.has_system && row.system == system as u32
        })
        .expect("a record");
    let mut record = MaybeUninit::uninit();
    assert_eq!(
        read(file, index, record.as_mut_ptr()),
        SidereonStatus::Ok,
        "{}",
        last()
    );
    sidereon_rinex_nav_file_free(file);
    record.assume_init()
}

/// Push a record into a file of a version and give what a reader finds, or the refusal.
unsafe fn pushed<T>(
    (major, minor): (u8, u8),
    push: unsafe extern "C" fn(*mut SidereonRinexNavFile, *const T) -> SidereonStatus,
    record: &T,
) -> Result<NavFile, String> {
    let file = new_file(major, minor);
    let status = push(file, record);
    let result = if status == SidereonStatus::Ok {
        Ok(parse_nav_file(&encoded(file)).unwrap())
    } else {
        assert_eq!(status, SidereonStatus::InvalidArgument);
        assert!((*file).inner.entries.is_empty());
        Err(last())
    };
    sidereon_rinex_nav_file_free(file);
    result
}

#[test]
fn a_glonass_record_keeps_or_refuses_the_fields_of_the_fourth_line() {
    const GOP: &str = "nav/BRDC00GOP_R_20210010000_01D_MN.rnx";
    type Change = fn(&mut SidereonGlonassRecord);
    let changes: [(&str, Change); 4] = [
        ("status_flags", |record| {
            (record.has_status_flags, record.status_flags) = (true, 179.0);
        }),
        ("l1_l2", |record| {
            record.has_l1_l2_group_delay_field_s = true;
            record.l1_l2_group_delay_field_s = 1.0e-9;
        }),
        ("urai", |record| {
            (record.has_urai, record.urai) = (true, 2.0);
        }),
        ("health_flags", |record| {
            (record.has_health_flags, record.health_flags) = (true, 1.0);
        }),
    ];
    unsafe {
        let mut good = first_record(
            GOP,
            SidereonGnssSystem::Glonass,
            sidereon_rinex_nav_file_glonass_record,
        );
        good.has_status_flags = false;
        good.has_l1_l2_group_delay_field_s = false;
        good.has_urai = false;
        good.has_health_flags = false;
        let push = sidereon_rinex_nav_file_push_glonass_record;
        let mut all = good;
        for (field, change) in changes {
            change(&mut all);
            let mut record = good;
            change(&mut record);
            for version in [(3, 2), (3, 4)] {
                assert!(pushed(version, push, &good).is_ok());
                let message = pushed(version, push, &record).unwrap_err();
                assert!(message.contains(field), "{message}");
            }
        }
        for version in [(3, 5), (4, 0)] {
            let back = pushed(version, push, &all).unwrap();
            let NavItem::Glonass(record) = &back.entries[0].item else {
                panic!("a GLONASS record");
            };
            assert_eq!(record.status_flags, Some(179.0));
            assert_eq!(record.l1_l2_group_delay_field_s, Some(1.0e-9));
            assert_eq!((record.urai, record.health_flags), (Some(2.0), Some(1.0)));
        }
    }
}

#[test]
fn a_record_refuses_values_that_its_version_has_no_place_for() {
    type Change = fn(&mut SidereonBroadcastRecord);
    unsafe {
        let read = sidereon_rinex_nav_file_broadcast_record;
        let push = sidereon_rinex_nav_file_push_broadcast_record;
        let gps = first_record(
            "nav/BRDC00IGS_R_20240050000_01D_MN_G03_G04_G05.rnx",
            SidereonGnssSystem::Gps,
            read,
        );
        let galileo = first_record(
            "nav/BRDC00GOP_R_20210010000_01D_MN.rnx",
            SidereonGnssSystem::Galileo,
            read,
        );
        let mut qzss = gps;
        qzss.sat_id = satellite_token_from_text("J02");
        qzss.message = SidereonNavMessage::QzssLnav as u32;
        qzss.issue_message = qzss.message;
        (qzss.has_fit_interval_s, qzss.fit_interval_s) = (true, 7200.0);
        let cases: [(&str, SidereonBroadcastRecord, &str, Change); 5] = [
            ("GPS", gps, "galileo_bgd", |record| {
                record.group_delays.has_galileo_bgd_e5a_e1_s = true;
                record.group_delays.galileo_bgd_e5a_e1_s = 1.0e-9;
            }),
            ("GPS", gps, "isc", |record| {
                record.group_delays.has_cnav_isc_l1ca_s = true;
                record.group_delays.cnav_isc_l1ca_s = 1.0e-9;
            }),
            ("Galileo", galileo, "fit_interval", |record| {
                (record.has_fit_interval_s, record.fit_interval_s) = (true, 14_400.0);
            }),
            ("QZSS", qzss, "fit_interval", |record| {
                (record.has_fit_interval_s, record.fit_interval_s) = (true, 21_600.0);
            }),
            ("GPS", gps, "toc", |record| record.toc.tow_s += 0.5),
        ];
        for (name, good, field, change) in cases {
            if let Err(message) = pushed((3, 4), push, &good) {
                panic!("{name}: {message}");
            }
            let mut record = good;
            change(&mut record);
            let message = pushed((3, 4), push, &record).unwrap_err();
            assert!(message.contains(field), "{name}: {message}");
        }
    }
}

/// A number that is not finite is refused by its name in every kind of frame.
#[test]
fn a_frame_refuses_a_number_that_is_not_finite() {
    unsafe {
        let mixed = parse(&mixed_text());
        macro_rules! refuse {
            ($read:ident, $push:ident, $index:expr, |$frame:ident| $change:expr, $field:expr) => {{
                let mut out = MaybeUninit::uninit();
                assert_eq!($read(mixed, $index, out.as_mut_ptr()), SidereonStatus::Ok);
                let good = out.assume_init();
                assert!(pushed((4, 2), $push, &good).is_ok());
                for value in [f64::NAN, f64::INFINITY] {
                    let mut $frame = good;
                    *$change = value;
                    let message = pushed((4, 2), $push, &$frame).unwrap_err();
                    assert!(message.contains($field), "{message}");
                }
            }};
        }
        refuse!(
            sidereon_rinex_nav_file_system_time_offset,
            sidereon_rinex_nav_file_push_system_time_offset,
            5,
            |frame| &mut frame.a0_s,
            "a0"
        );
        refuse!(
            sidereon_rinex_nav_file_earth_orientation,
            sidereon_rinex_nav_file_push_earth_orientation,
            6,
            |frame| &mut frame.yp_arcsec[1],
            "yp"
        );
        refuse!(
            sidereon_rinex_nav_file_ionosphere_frame,
            sidereon_rinex_nav_file_push_ionosphere_frame,
            8,
            |frame| &mut frame.values[2],
            "values"
        );
        sidereon_rinex_nav_file_free(mixed);
    }
}

#[test]
fn a_list_that_is_not_there_is_refused_whatever_its_count() {
    unsafe {
        let file = new_file(3, 4);
        let before = encoded(file);
        for count in [1, 1 << 38, 1 << 61, usize::MAX] {
            for status in [
                sidereon_rinex_nav_file_set_header_texts(
                    file,
                    SidereonRinexNavHeaderText::Comment as u32,
                    ptr::null(),
                    count,
                ),
                sidereon_rinex_nav_file_set_iono_rows(file, ptr::null(), count),
                sidereon_rinex_nav_file_set_time_system_corrections(file, ptr::null(), count),
            ] {
                assert!(
                    matches!(
                        status,
                        SidereonStatus::InvalidArgument | SidereonStatus::NullPointer
                    ),
                    "{status:?}"
                );
            }
        }
        assert_eq!(encoded(file), before);
        sidereon_rinex_nav_file_free(file);
    }
}

#[test]
fn ionosphere_rows_go_with_the_sets_of_the_header() {
    unsafe {
        let file = parse(&mixed_text());
        let good = iono_rows(file);
        let sets = (*file).inner.header.iono;
        let mut incomplete = good.clone();
        incomplete[1].has_value[2] = false;
        let mut wide = good.clone();
        wide[0].values[0] = f64::NAN;
        for (rows, text) in [(incomplete, "2"), (wide, "1")] {
            assert_eq!(
                sidereon_rinex_nav_file_set_iono_rows(file, rows.as_ptr(), rows.len()),
                SidereonStatus::InvalidArgument
            );
            assert!(last().contains(text), "{}", last());
            assert_eq!((*file).inner.header.iono, sets);
            assert_eq!(iono_rows(file).len(), good.len());
        }
        assert_eq!(
            sidereon_rinex_nav_file_set_iono_rows(file, good.as_ptr(), 2),
            SidereonStatus::Ok
        );
        let header = &(*file).inner.header;
        assert_eq!((header.iono.gps, header.iono.galileo), (sets.gps, None));
        sidereon_rinex_nav_file_free(file);
    }
}

fn ionosphere_text(marker: &str, hour: u32, values: &[f64]) -> String {
    let first: String = values[..3].iter().map(|&value| field(value)).collect();
    let mut text = format!("> ION {marker}\n    2025 09 01 {hour:02} 00 00{first}\n");
    for values in values[3..].chunks(4) {
        text += &row(values);
    }
    text
}

fn version_4(body: &str) -> String {
    let header = |content: &str, label: &str| format!("{content:<60}{label}\n");
    header(
        "     4.02           NAVIGATION DATA     M",
        "RINEX VERSION / TYPE",
    ) + &header("", "END OF HEADER")
        + body
}

#[test]
fn frames_of_a_system_and_frames_for_an_area_are_read_and_built() {
    let l1nv = |marker: &str, hour, a0| {
        let first = format!(
            "> ION {marker}\n    2025 09 01 {hour:02} 00 00{}\n",
            field(2.0)
        );
        first
            + &row(&[a0, 1.0e-8, -6.0e-8, -1.0e-7])
            + &row(&[9.0e4, 1.0e5, -7.0e4, -5.0e5])
            + &row(&[60.0, 100.0, 0.0, 40.0])
    };
    let regions: [([f64; 4], [f64; 4]); 3] = [
        ([12.0, 0.5, 0.01, 1.0], [30.0, 90.0, -80.0, 0.0]),
        ([13.0, 0.6, 0.02, 0.0], [30.0, 90.0, 0.0, 40.0]),
        ([14.0, 0.7, 0.03, 1.0], [90.0, 130.0, -80.0, 40.0]),
    ];
    let nequick = |marker: &str| {
        let mut text = format!("> ION {marker}\n    2025 09 01 08 00 00{}\n", field(3.0));
        for (coefficients, area) in &regions {
            text += &(row(coefficients) + &row(area));
        }
        text
    };
    let klobuchar = [1.0e-8, 0.0, 0.0, 0.0, 9.0e4, 0.0, 0.0, 0.0];
    let with_region = [&klobuchar[..], &[1.0]].concat();
    let time_offset = format!(
        "> STO R   FDMA\n    2025 09 01 00 00 00 {:<18} {:<18} {:<18}\n{}",
        "GLUT",
        "",
        "UTC(SU)",
        row(&[173_500.0, -8.0e-8, 0.0, 0.0])
    );
    let text = version_4(
        &[
            l1nv("I   L1NV KLOB", 8, 2.0e-8),
            l1nv("I10 L1NV KLOB", 9, 3.0e-8),
            nequick("I   L1NV NEQN"),
            nequick("I10 L1NV NEQN"),
            ionosphere_text("G   LNAV", 8, &[&klobuchar[..], &[]].concat()),
            ionosphere_text("J02 CNVX WIDE", 8, &klobuchar),
            ionosphere_text("J02 CNVX JAPN", 8, &klobuchar),
            ionosphere_text("J02 CNVX", 9, &with_region),
            time_offset,
        ]
        .concat(),
    );
    unsafe {
        let file = parse(&text);
        assert_eq!(encoded(file), text);
        let items: Vec<u32> = (0..9).map(|index| entry(file, index).item).collect();
        use SidereonRinexNavItem as Item;
        let ion = Item::IonosphereFrame as u32;
        let neqn = Item::NavicNequick as u32;
        let sto = Item::SystemTimeOffset as u32;
        assert_eq!(items, [ion, ion, neqn, neqn, ion, ion, ion, ion, sto]);
        let satellites: Vec<_> = [0, 1, 4]
            .into_iter()
            .map(|index| entry_text(file, index, SidereonRinexNavEntryText::Satellite))
            .collect();
        assert_eq!(
            satellites,
            [Some("I"), Some("I10"), Some("G")].map(|t| t.map(String::from))
        );

        let frame = |index| {
            let mut out = MaybeUninit::<SidereonRinexNavIonosphereFrame>::uninit();
            assert_eq!(
                sidereon_rinex_nav_file_ionosphere_frame(file, index, out.as_mut_ptr()),
                SidereonStatus::Ok
            );
            out.assume_init()
        };
        let area = |index| {
            let mut out = MaybeUninit::<SidereonRinexNavIonosphereArea>::uninit();
            let status = sidereon_rinex_nav_file_ionosphere_area(file, index, out.as_mut_ptr());
            (status, out.assume_init())
        };
        let navic = frame(0);
        assert_eq!(navic.satellite.bytes[0], 0);
        assert_eq!(navic.system, SidereonGnssSystem::Navic as u32);
        let regions_of: Vec<_> = (5..8)
            .map(|index| {
                let frame = frame(index);
                frame.has_region_code.then_some(frame.region_code)
            })
            .collect();
        assert_eq!(regions_of, [Some(0.0), Some(1.0), Some(1.0)]);
        let (status, stated) = area(1);
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(
            (
                stated.has_issue_of_data,
                stated.issue_of_data,
                stated.has_area
            ),
            (true, 2.0, true)
        );
        assert_eq!(stated.area.longitude_deg, [60.0, 100.0]);
        assert_eq!(stated.area.latitude_deg, [0.0, 40.0]);
        let (status, stated) = area(4);
        assert_eq!(status, SidereonStatus::Ok);
        assert!(!stated.has_issue_of_data && !stated.has_area);
        assert_eq!(area(2).0, SidereonStatus::InvalidArgument);

        let mut out = MaybeUninit::<SidereonRinexNavNavicNequick>::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_navic_nequick(file, 3, out.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let read = out.assume_init();
        assert!(read.has_issue_of_data);
        assert_eq!(read.issue_of_data, 3.0);
        for (region, (values, limits)) in read.regions.iter().zip(&regions) {
            assert_eq!(region.coefficients, values[..3]);
            assert!(region.has_disturbance_flag);
            assert_eq!(region.disturbance_flag, values[3]);
            assert_eq!(region.longitude_deg, limits[..2]);
            assert_eq!(region.modip_deg, limits[2..]);
        }
        assert_eq!(
            sidereon_rinex_nav_file_navic_nequick(file, 0, out.as_mut_ptr()),
            SidereonStatus::InvalidArgument
        );
        let mut foreign = read;
        foreign.satellite = satellite_token_from_text("G01");
        let push = sidereon_rinex_nav_file_push_navic_nequick;
        assert!(pushed((4, 2), push, &read).is_ok());
        assert!(pushed((4, 2), push, &foreign).is_err());
        assert!(pushed((3, 5), push, &read).is_err());

        // Built again from the values.
        let built = new_file(4, 2);
        assert_eq!(push_values(built, file), 9);
        let written = encoded(built);
        // Version 4.02 states the area as the subtype, not as a ninth value.
        let text = text.replace(
            &ionosphere_text("J02 CNVX", 9, &with_region),
            &ionosphere_text("J02 CNVX JAPN", 9, &klobuchar),
        );
        assert_eq!(
            written[written.find("> ION").unwrap()..],
            text[text.find("> ION").unwrap()..]
        );
        sidereon_rinex_nav_file_free(built);
        sidereon_rinex_nav_file_free(file);
    }
}

/// Version 4.00 has no message L1NV, the frame time of GLONASS counts in the way of the
/// version, and a file read with a frame its version lacks is written as it was.
#[test]
fn values_go_into_a_version_as_it_states_them() {
    unsafe {
        let offset = |marker: &str| {
            format!(
                "> STO {marker}\n    2025 09 01 00 00 00 {:<18} {:<18} {:<18}\n{}",
                "IRGP",
                "",
                "UTC(NPLI)",
                row(&[173_500.0, -8.0e-8, 0.0, 0.0])
            )
        };
        let text = version_4(&offset("I10 L1NV"));
        let file = parse(&text);
        let mut frame = MaybeUninit::uninit();
        assert_eq!(
            sidereon_rinex_nav_file_system_time_offset(file, 0, frame.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let frame = frame.assume_init();
        sidereon_rinex_nav_file_free(file);
        let push = sidereon_rinex_nav_file_push_system_time_offset;
        let message = pushed((4, 0), push, &frame).unwrap_err();
        assert!(message.contains("L1NV"), "{message}");
        assert!(pushed((4, 2), push, &frame).is_ok());

        // The same frame in a file that says 4.00 is a departure and no error.
        let older = text.replacen("4.02", "4.00", 1);
        let file = parse(&older);
        assert_eq!((*file).inner.entries.len(), 1);
        assert_eq!(encoded(file), older);
        sidereon_rinex_nav_file_free(file);

        let read = sidereon_rinex_nav_file_glonass_record;
        let push = sidereon_rinex_nav_file_push_glonass_record;
        let mut record = first_record(
            "nav/BRDC00GOP_R_20210010000_01D_MN.rnx",
            SidereonGnssSystem::Glonass,
            read,
        );
        // Fields that version 2.11 has no place for.
        record.has_status_flags = false;
        record.has_l1_l2_group_delay_field_s = false;
        record.has_urai = false;
        record.has_health_flags = false;
        // From the Friday of the file to the Wednesday before it.
        let days = 2.0 * 86_400.0;
        record.toe_utc_j2000_s -= days;
        record.epoch_utc_j2000_s -= days;
        let day_s = (record.epoch_utc_j2000_s + 43_200.0).rem_euclid(86_400.0);
        let shift = 41_400.0 - day_s;
        record.toe_utc_j2000_s += shift;
        record.epoch_utc_j2000_s += shift;
        (record.has_message_frame_time_s, record.message_frame_time_s) = (true, 300_600.0);
        let glonass = |major, record: &SidereonGlonassRecord| {
            let file = new_file(major, if major == 2 { 11 } else { 4 });
            if major == 2 {
                let mut stated = header(file);
                stated.file_type = u32::from('G');
                assert_eq!(
                    sidereon_rinex_nav_file_set_header(file, &stated),
                    SidereonStatus::Ok,
                    "{}",
                    last()
                );
            }
            assert_eq!(push(file, record), SidereonStatus::Ok, "{}", last());
            let again = parse(&encoded(file));
            let mut out = MaybeUninit::uninit();
            assert_eq!(read(again, 0, out.as_mut_ptr()), SidereonStatus::Ok);
            sidereon_rinex_nav_file_free(again);
            sidereon_rinex_nav_file_free(file);
            out.assume_init()
        };
        let second = glonass(2, &record);
        assert_eq!(second.message_frame_time_s, 41_400.0);
        // The record read from version 2 is one of that version.
        assert_eq!(glonass(2, &second).message_frame_time_s, 41_400.0);
        assert_eq!(glonass(3, &record).message_frame_time_s, 300_600.0);
    }
}
