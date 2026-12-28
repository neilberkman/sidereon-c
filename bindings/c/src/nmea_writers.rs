//! NMEA sentences from own values, and an accumulator with a start date and a limit.

use super::*;
use crate::nmea::{
    nmea_copy_result, nmea_gga_quality_from_c, nmea_talker_from_c, nmea_write_error, NmeaOutput,
    SidereonNmeaAccumulator, NMEA_TALKER_C_BYTES,
};
use sidereon_core::nmea::{
    write_gga, write_gns, write_hdt, write_proprietary, write_rot, write_ths, Gga, Gns, GnsMode,
    Hdt, NmeaAccumulator, NmeaCoordinate, NmeaDate, NmeaError, NmeaTime, ProprietarySentence,
    RmcStatus, Rot, Ths, ThsMode,
};

/// Most digits after the decimal point of the minutes of a coordinate.
const MAX_COORDINATE_DECIMALS: u8 = 9;

/// Smallest limit of sentences of an accumulator.
const MIN_SENTENCES_PER_EPOCH: usize = 16;

/// Options of an NMEA accumulator. Fill it with
/// sidereon_nmea_accumulator_options_init.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidereonNmeaAccumulatorOptions {
    /// Whether the date below is stated. Sentences such as GGA have a time without a date:
    /// their epochs take this date until a sentence states one, and the next day after
    /// midnight.
    pub has_date: bool,
    /// Year of the date, four digits.
    pub year: u16,
    /// Month, 1 to 12.
    pub month: u8,
    /// Day of the month.
    pub day: u8,
    /// Number of sentences after which an epoch is closed with a warning, at least 16.
    pub max_sentences_per_epoch: usize,
}

/// Fill *out with the options of sidereon_nmea_accumulator_new: no date and 256 sentences.
///
/// Safety: out is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_options_init(
    out: *mut SidereonNmeaAccumulatorOptions,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_accumulator_options_init";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_uninit_out(out, OP, "out")).write(SidereonNmeaAccumulatorOptions {
            has_date: false,
            year: 0,
            month: 0,
            day: 0,
            max_sentences_per_epoch: 256,
        });
        SidereonStatus::Ok
    })
}

/// Create an NMEA accumulator with a start date and a limit of sentences for an epoch.
///
/// Safety: options points to a SidereonNmeaAccumulatorOptions; out_accumulator points to
/// handle storage. Release the handle with sidereon_nmea_accumulator_free.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_accumulator_new_with_options(
    options: *const SidereonNmeaAccumulatorOptions,
    out_accumulator: *mut *mut SidereonNmeaAccumulator,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_accumulator_new_with_options";
    clear_outputs!([out_accumulator], [options]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_accumulator, OP, "out_accumulator"));
        let options = c_try!(require_ref(options, OP, "options"));
        if options.max_sentences_per_epoch < MIN_SENTENCES_PER_EPOCH {
            return extra_invalid_arg(
                OP,
                format!("max_sentences_per_epoch must be at least {MIN_SENTENCES_PER_EPOCH}"),
            );
        }
        let accumulator = if options.has_date {
            NmeaAccumulator::with_date(c_try!(NmeaDate::new(
                options.year,
                options.month,
                options.day
            )
            .map_err(|error| extra_invalid_arg(OP, error))))
        } else {
            NmeaAccumulator::new()
        };
        write_boxed_handle(
            out,
            SidereonNmeaAccumulator::over(
                accumulator.with_max_sentences_per_epoch(options.max_sentences_per_epoch),
            ),
        );
        SidereonStatus::Ok
    })
}

/// Values that the GGA and GNS sentences share. A struct filled with zeros states none of
/// them, and their fields are empty in the sentence.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonNmeaFix {
    /// Whether the time is stated.
    pub has_time: bool,
    /// UTC second of the day, cut to hundredths, from 0 to below 86400.
    pub utc_seconds_of_day: f64,
    /// Whether the position is stated.
    pub has_position: bool,
    /// Latitude, degrees.
    pub latitude_deg: f64,
    /// Longitude, degrees, positive east.
    pub longitude_deg: f64,
    /// Digits after the decimal point of the minutes of the coordinates, 0 to 9. One unit
    /// of the fourth is 0.2 m; 0 gives whole minutes.
    pub coordinate_decimals: u8,
    /// Whether the number of satellites is stated.
    pub has_satellites_used: bool,
    /// Satellites in use, 0 to 99.
    pub satellites_used: u8,
    /// Whether the dilution of precision is stated.
    pub has_hdop: bool,
    /// Horizontal dilution of precision, not negative.
    pub hdop: f64,
    /// Whether the altitude is stated.
    pub has_altitude_msl_m: bool,
    /// Altitude above mean sea level, metres. The ellipsoidal height is this plus the
    /// geoid separation.
    pub altitude_msl_m: f64,
    /// Whether the geoid separation is stated.
    pub has_geoid_separation_m: bool,
    /// Height of the geoid above the ellipsoid, metres.
    pub geoid_separation_m: f64,
    /// Whether the age of the differential corrections is stated.
    pub has_differential_age_s: bool,
    /// Age of the differential corrections, seconds, not negative.
    pub differential_age_s: f64,
    /// Whether the reference station is stated.
    pub has_differential_station_id: bool,
    /// Number of the reference station, 0 to 9999.
    pub differential_station_id: u16,
}

/// A GGA sentence.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SidereonNmeaGgaFields {
    /// Two characters and a NUL, such as GP or GN.
    pub talker: [c_char; NMEA_TALKER_C_BYTES],
    /// Time, position and corrections.
    pub fix: SidereonNmeaFix,
    /// Whether the quality is stated.
    pub has_quality: bool,
    /// Quality of the fix: 0 none, 1 autonomous, 2 differential, 4 fixed and 5 float
    /// ambiguities, and the others of the standard.
    pub quality: u32,
}

/// A GNS sentence.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonNmeaGnsFields {
    /// Two characters and a NUL, such as GN.
    pub talker: [c_char; NMEA_TALKER_C_BYTES],
    /// Time, position and corrections.
    pub fix: SidereonNmeaFix,
    /// Modes of GPS, GLONASS, Galileo, BeiDou, QZSS and NavIC, one capital letter each: N
    /// none, A autonomous, D differential, P precise, R fixed and F float ambiguities, E
    /// estimated, M manual, S simulator. NULL leaves the field empty.
    pub mode_indicator: *const c_char,
    /// Navigational status, such as S, C, U or V; 0 leaves it out.
    pub navigational_status: c_char,
}

/// The values of a fix as the engine takes them.
struct Fix {
    time: Option<NmeaTime>,
    latitude: Option<NmeaCoordinate>,
    longitude: Option<NmeaCoordinate>,
    satellites_used: Option<u8>,
    hdop: Option<f64>,
    altitude_msl_m: Option<f64>,
    geoid_separation_m: Option<f64>,
    differential_age_s: Option<f64>,
    differential_station_id: Option<u16>,
}

fn refused(field: &'static str, reason: &'static str) -> NmeaError {
    NmeaError::InvalidInput { field, reason }
}

fn stated(
    present: bool,
    value: f64,
    minimum: f64,
    field: &'static str,
) -> Result<Option<f64>, NmeaError> {
    match (present, value < minimum) {
        (false, _) => Ok(None),
        (true, true) => Err(refused(field, "must not be negative")),
        (true, false) => Ok(Some(value)),
    }
}

impl SidereonNmeaFix {
    fn to_core(self) -> Result<Fix, NmeaError> {
        let coordinate = |value: f64, latitude: bool, field| {
            self.has_position
                .then(|| NmeaCoordinate::from_degrees(value, latitude, self.coordinate_decimals))
                .transpose()
                .map_err(|error| match error {
                    // The engine has one name for the latitude and the longitude.
                    NmeaError::InvalidInput {
                        field: "coordinate",
                        reason,
                    } if self.coordinate_decimals <= MAX_COORDINATE_DECIMALS => {
                        refused(field, reason)
                    }
                    error => error,
                })
        };
        if self.has_satellites_used && self.satellites_used > 99 {
            return Err(refused("satellites_used", "must be in 0..=99"));
        }
        if self.has_differential_station_id && self.differential_station_id > 9999 {
            return Err(refused("differential_station_id", "must be in 0..=9999"));
        }
        let any = f64::NEG_INFINITY;
        Ok(Fix {
            time: self
                .has_time
                .then(|| NmeaTime::from_seconds_of_day_floor_centis(self.utc_seconds_of_day))
                .transpose()?,
            latitude: coordinate(self.latitude_deg, true, "latitude_deg")?,
            longitude: coordinate(self.longitude_deg, false, "longitude_deg")?,
            satellites_used: self.has_satellites_used.then_some(self.satellites_used),
            hdop: stated(self.has_hdop, self.hdop, 0.0, "hdop")?,
            altitude_msl_m: stated(
                self.has_altitude_msl_m,
                self.altitude_msl_m,
                any,
                "altitude_msl_m",
            )?,
            geoid_separation_m: stated(
                self.has_geoid_separation_m,
                self.geoid_separation_m,
                any,
                "geoid_separation_m",
            )?,
            differential_age_s: stated(
                self.has_differential_age_s,
                self.differential_age_s,
                0.0,
                "differential_age_s",
            )?,
            differential_station_id: self
                .has_differential_station_id
                .then_some(self.differential_station_id),
        })
    }
}

/// A character of a C string field; 0 leaves it out.
fn character(value: c_char) -> Option<char> {
    (value != 0).then(|| char::from(value.to_ne_bytes()[0]))
}

/// Write a GGA sentence with the altitude above mean sea level and the geoid separation
/// apart. sidereon_nmea_write_gga puts an ellipsoidal height in the field of the altitude
/// and 0 in that of the separation. The sentence ends with its checksum, CR and LF, and has
/// no NUL. Output uses the variable-length contract documented in the header.
///
/// Safety: fields points to a SidereonNmeaGgaFields; out points to len bytes or is NULL
/// when len is 0; out_written and out_required are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_write_gga_fields(
    fields: *const SidereonNmeaGgaFields,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_write_gga_fields";
    clear_outputs!([out_written, out_required; out => len], [fields]);
    let output = NmeaOutput::new(out, len, out_written, out_required);
    nmea_copy_result(OP, output, || {
        let fields = require_ref(fields, OP, "fields")?;
        let talker = nmea_talker_from_c(OP, &fields.talker)?;
        let quality = fields
            .has_quality
            .then(|| nmea_gga_quality_from_c(OP, fields.quality))
            .transpose()?;
        fields
            .fix
            .to_core()
            .and_then(|fix| {
                write_gga(
                    talker,
                    &Gga {
                        time: fix.time,
                        latitude: fix.latitude,
                        longitude: fix.longitude,
                        quality,
                        satellites_used: fix.satellites_used,
                        hdop: fix.hdop,
                        altitude_msl_m: fix.altitude_msl_m,
                        geoid_separation_m: fix.geoid_separation_m,
                        differential_age_s: fix.differential_age_s,
                        differential_station_id: fix.differential_station_id,
                    },
                )
            })
            .map_err(|error| nmea_write_error(OP, &error))
    })
}

/// Write a GNS sentence. Output as sidereon_nmea_write_gga_fields.
///
/// Safety: fields points to a SidereonNmeaGnsFields whose mode_indicator is NULL or a C
/// string; the rest as sidereon_nmea_write_gga_fields.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_write_gns(
    fields: *const SidereonNmeaGnsFields,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_write_gns";
    clear_outputs!([out_written, out_required; out => len], [fields]);
    let output = NmeaOutput::new(out, len, out_written, out_required);
    nmea_copy_result(OP, output, || {
        let fields = require_ref(fields, OP, "fields")?;
        let talker = nmea_talker_from_c(OP, &fields.talker)?;
        let modes = if fields.mode_indicator.is_null() {
            String::new()
        } else {
            parse_c_string_allow_empty(OP, "mode_indicator", fields.mode_indicator)?
        };
        let mut gns = Gns::new();
        gns.mode_indicator = modes.chars().map(GnsMode::from_char).collect();
        gns.navigational_status = character(fields.navigational_status);
        fields
            .fix
            .to_core()
            .and_then(|fix| {
                gns.time = fix.time;
                gns.latitude = fix.latitude;
                gns.longitude = fix.longitude;
                gns.satellites_used = fix.satellites_used;
                gns.hdop = fix.hdop;
                gns.altitude_msl_m = fix.altitude_msl_m;
                gns.geoid_separation_m = fix.geoid_separation_m;
                gns.differential_age_s = fix.differential_age_s;
                gns.differential_station_id = fix.differential_station_id;
                write_gns(talker, &gns)
            })
            .map_err(|error| nmea_write_error(OP, &error))
    })
}

unsafe fn talker_text(
    op: &str,
    talker: *const c_char,
) -> Result<sidereon_core::nmea::NmeaTalker, SidereonStatus> {
    let text = parse_c_string(op, "talker", talker)?;
    if text.len() != 2 || !text.is_ascii() {
        return Err(extra_invalid_arg(
            op,
            "talker must be exactly two ASCII bytes",
        ));
    }
    nmea_talker_from_c(op, &fixed_c_chars::<NMEA_TALKER_C_BYTES>(&text))
}

/// Write an HDT sentence, the true heading. Without a heading its field is empty. Output as
/// sidereon_nmea_write_gga_fields.
///
/// Safety: talker is a C string of two characters; the rest as
/// sidereon_nmea_write_gga_fields.
#[no_mangle]
pub unsafe extern "C" fn sidereon_nmea_write_hdt(
    talker: *const c_char,
    has_heading: bool,
    heading_true_deg: f64,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_write_hdt";
    clear_outputs!([out_written, out_required; out => len], [talker]);
    let output = NmeaOutput::new(out, len, out_written, out_required);
    nmea_copy_result(OP, output, || {
        let talker = talker_text(OP, talker)?;
        Hdt::new(has_heading.then_some(heading_true_deg))
            .and_then(|hdt| write_hdt(talker, &hdt))
            .map_err(|error| nmea_write_error(OP, &error))
    })
}

/// Write a THS sentence, the true heading with its mode: A autonomous, E estimated, M
/// manual, S simulator, V not valid; 0 leaves the mode empty. Output as
/// sidereon_nmea_write_gga_fields.
///
/// Safety: as sidereon_nmea_write_hdt.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_nmea_write_ths(
    talker: *const c_char,
    has_heading: bool,
    heading_true_deg: f64,
    mode: c_char,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_write_ths";
    clear_outputs!([out_written, out_required; out => len], [talker]);
    let output = NmeaOutput::new(out, len, out_written, out_required);
    nmea_copy_result(OP, output, || {
        let talker = talker_text(OP, talker)?;
        Ths::new(
            has_heading.then_some(heading_true_deg),
            character(mode).map(ThsMode::from_char),
        )
        .and_then(|ths| write_ths(talker, &ths))
        .map_err(|error| nmea_write_error(OP, &error))
    })
}

/// Write a ROT sentence, the rate of turn in degrees per minute, negative to port. status
/// is A for valid and V for not valid; 0 leaves it empty. Output as
/// sidereon_nmea_write_gga_fields.
///
/// Safety: as sidereon_nmea_write_hdt.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_nmea_write_rot(
    talker: *const c_char,
    has_rate: bool,
    rate_of_turn_deg_min: f64,
    status: c_char,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_write_rot";
    clear_outputs!([out_written, out_required; out => len], [talker]);
    let output = NmeaOutput::new(out, len, out_written, out_required);
    nmea_copy_result(OP, output, || {
        let talker = talker_text(OP, talker)?;
        let status = character(status).map(|status| match status {
            'A' => RmcStatus::Valid,
            'V' => RmcStatus::Warning,
            other => RmcStatus::Other(other),
        });
        Rot::new(has_rate.then_some(rate_of_turn_deg_min), status)
            .and_then(|rot| write_rot(talker, &rot))
            .map_err(|error| nmea_write_error(OP, &error))
    })
}

/// Write a proprietary sentence. address is the text after the dollar sign, a P with the
/// code of the maker and the type, such as PUBX. fields are the texts between the commas.
/// Without with_checksum the sentence has none. Output as sidereon_nmea_write_gga_fields.
///
/// Safety: address is a C string; fields points to field_count C strings or is NULL when
/// there are none; the rest as sidereon_nmea_write_gga_fields.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn sidereon_nmea_write_proprietary(
    address: *const c_char,
    fields: *const *const c_char,
    field_count: usize,
    with_checksum: bool,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_nmea_write_proprietary";
    clear_outputs!([out_written, out_required; out => len], [address, fields => field_count]);
    let output = NmeaOutput::new(out, len, out_written, out_required);
    nmea_copy_result(OP, output, || {
        let address = parse_c_string(OP, "address", address)?;
        let fields: Vec<_> = require_slice(fields, field_count, OP, "fields")?
            .iter()
            .map(|&field| parse_c_string_allow_empty(OP, "fields", field))
            .collect::<Result<_, _>>()?;
        if with_checksum {
            ProprietarySentence::new(address, fields)
        } else {
            ProprietarySentence::without_checksum(address, fields)
        }
        .and_then(|sentence| write_proprietary(&sentence))
        .map_err(|error| nmea_write_error(OP, &error))
    })
}
