//! The GGA message without a client, and all record types of an NTRIP sourcetable.

use super::*;
use crate::geometry_source::write_list;
use crate::ntrip::{
    map_ntrip_error, ntrip_auth_to_c, ntrip_field_bool, ntrip_field_f64, ntrip_field_u16,
    ntrip_gga_position_from_c, SidereonNtripGgaPosition, SidereonNtripSourcetable,
    NTRIP_FIELD_C_BYTES, NTRIP_MISC_C_BYTES,
};
use sidereon_core::ntrip::{format_gga, CasRecord, NetRecord, Sourcetable, SourcetableRecord};

/// Write the GGA sentence that a caster takes as the position of a client, without a
/// client. It ends with CR and LF and has no NUL. utc_seconds_of_day is cut to hundredths
/// and lies from 0 to below 86400. Output uses the variable-length contract documented in
/// the header.
///
/// Safety: position points to a SidereonNtripGgaPosition; out points to len bytes or is
/// NULL when len is 0; out_written and out_required are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ntrip_format_gga(
    position: *const SidereonNtripGgaPosition,
    utc_seconds_of_day: f64,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ntrip_format_gga";
    clear_outputs!([out_written, out_required; out => len], [position]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let position = ntrip_gga_position_from_c(c_try!(require_ref(position, OP, "position")));
        let bytes =
            c_try!(format_gga(&position, utc_seconds_of_day)
                .map_err(|error| map_ntrip_error(OP, error)));
        write_list(OP, &bytes, out, len, out_written, out_required)
    })
}

/// Type of a record of a sourcetable.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SidereonNtripRecordKind {
    /// STR, a stream.
    Stream = 0,
    /// CAS, a caster.
    Caster = 1,
    /// NET, a network.
    Network = 2,
    /// Another type.
    Other = 3,
}

/// CAS record of a sourcetable. A text that is longer than its field is cut;
/// sidereon_ntrip_sourcetable_record_field gives it in full. A has_ value of false marks an
/// empty field or one that is no number.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNtripCasterInfo {
    /// Index of the record in the table.
    pub record_index: usize,
    /// Host of the caster.
    pub host: [c_char; NTRIP_FIELD_C_BYTES],
    /// Whether the port is stated.
    pub has_port: bool,
    /// Port of the caster.
    pub port: u16,
    /// Name of the caster.
    pub identifier: [c_char; NTRIP_FIELD_C_BYTES],
    /// Institution that runs it.
    pub operator_name: [c_char; NTRIP_FIELD_C_BYTES],
    /// Whether the next field is stated.
    pub has_nmea_required: bool,
    /// Whether the caster takes a GGA message.
    pub nmea_required: bool,
    /// Country code.
    pub country: [c_char; NTRIP_FIELD_C_BYTES],
    /// Whether the latitude is stated.
    pub has_lat_deg: bool,
    /// Latitude, degrees.
    pub lat_deg: f64,
    /// Whether the longitude is stated.
    pub has_lon_deg: bool,
    /// Longitude, degrees.
    pub lon_deg: f64,
    /// Host to use when this one does not answer.
    pub fallback_host: [c_char; NTRIP_FIELD_C_BYTES],
    /// Whether its port is stated.
    pub has_fallback_port: bool,
    /// Port of that host.
    pub fallback_port: u16,
    /// The rest of the record.
    pub misc: [c_char; NTRIP_MISC_C_BYTES],
}

/// NET record of a sourcetable. Texts and has_ values are as in SidereonNtripCasterInfo.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SidereonNtripNetworkInfo {
    /// Index of the record in the table.
    pub record_index: usize,
    /// Name of the network.
    pub identifier: [c_char; NTRIP_FIELD_C_BYTES],
    /// Institution that runs it.
    pub operator_name: [c_char; NTRIP_FIELD_C_BYTES],
    /// Authentication, a SidereonNtripSourcetableAuth.
    pub authentication: u32,
    /// Whether the next field is stated.
    pub has_fee: bool,
    /// Whether the network costs a fee.
    pub fee: bool,
    /// Address of the page about the network.
    pub web_net: [c_char; NTRIP_FIELD_C_BYTES],
    /// Address of the page about its streams.
    pub web_str: [c_char; NTRIP_FIELD_C_BYTES],
    /// Address for the registration.
    pub web_reg: [c_char; NTRIP_FIELD_C_BYTES],
    /// The rest of the record.
    pub misc: [c_char; NTRIP_MISC_C_BYTES],
}

fn caster_to_c(record_index: usize, record: &CasRecord) -> SidereonNtripCasterInfo {
    let (has_port, port) = ntrip_field_u16(&record.port);
    let (has_nmea_required, nmea_required) = ntrip_field_bool(&record.nmea_required);
    let (has_lat_deg, lat_deg) = ntrip_field_f64(&record.lat_deg);
    let (has_lon_deg, lon_deg) = ntrip_field_f64(&record.lon_deg);
    let (has_fallback_port, fallback_port) = ntrip_field_u16(&record.fallback_port);
    SidereonNtripCasterInfo {
        record_index,
        host: fixed_c_chars(&record.host),
        has_port,
        port,
        identifier: fixed_c_chars(&record.identifier),
        operator_name: fixed_c_chars(&record.operator),
        has_nmea_required,
        nmea_required,
        country: fixed_c_chars(&record.country),
        has_lat_deg,
        lat_deg,
        has_lon_deg,
        lon_deg,
        fallback_host: fixed_c_chars(&record.fallback_host),
        has_fallback_port,
        fallback_port,
        misc: fixed_c_chars(&record.misc),
    }
}

fn network_to_c(record_index: usize, record: &NetRecord) -> SidereonNtripNetworkInfo {
    let (has_fee, fee) = ntrip_field_bool(&record.fee);
    SidereonNtripNetworkInfo {
        record_index,
        identifier: fixed_c_chars(&record.identifier),
        operator_name: fixed_c_chars(&record.operator),
        authentication: ntrip_auth_to_c(&record.authentication),
        has_fee,
        fee,
        web_net: fixed_c_chars(&record.web_net),
        web_str: fixed_c_chars(&record.web_str),
        web_reg: fixed_c_chars(&record.web_reg),
        misc: fixed_c_chars(&record.misc),
    }
}

/// List the caster records. Output uses the variable-length contract documented in the
/// header.
///
/// Safety: table is live; out points to len rows or is NULL when len is 0; out_written and
/// out_required are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ntrip_sourcetable_casters(
    table: *const SidereonNtripSourcetable,
    out: *mut SidereonNtripCasterInfo,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ntrip_sourcetable_casters";
    clear_outputs!([out_written, out_required; out => len], [table]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let rows: Vec<_> = c_try!(require_ref(table, OP, "table"))
            .inner
            .records
            .iter()
            .enumerate()
            .filter_map(|(index, record)| match record {
                SourcetableRecord::Cas(record) => Some(caster_to_c(index, record)),
                _ => None,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// List the network records as sidereon_ntrip_sourcetable_casters.
///
/// Safety: as sidereon_ntrip_sourcetable_casters.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ntrip_sourcetable_networks(
    table: *const SidereonNtripSourcetable,
    out: *mut SidereonNtripNetworkInfo,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ntrip_sourcetable_networks";
    clear_outputs!([out_written, out_required; out => len], [table]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let rows: Vec<_> = c_try!(require_ref(table, OP, "table"))
            .inner
            .records
            .iter()
            .enumerate()
            .filter_map(|(index, record)| match record {
                SourcetableRecord::Net(record) => Some(network_to_c(index, record)),
                _ => None,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// List the types of all records in the order of the table. Output as
/// sidereon_ntrip_sourcetable_casters.
///
/// Safety: as sidereon_ntrip_sourcetable_casters.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ntrip_sourcetable_record_kinds(
    table: *const SidereonNtripSourcetable,
    out: *mut SidereonNtripRecordKind,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ntrip_sourcetable_record_kinds";
    clear_outputs!([out_written, out_required; out => len], [table]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let rows: Vec<_> = c_try!(require_ref(table, OP, "table"))
            .inner
            .records
            .iter()
            .map(|record| match record {
                SourcetableRecord::Str(_) => SidereonNtripRecordKind::Stream,
                SourcetableRecord::Cas(_) => SidereonNtripRecordKind::Caster,
                SourcetableRecord::Net(_) => SidereonNtripRecordKind::Network,
                SourcetableRecord::Other(_) => SidereonNtripRecordKind::Other,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

/// The texts of a record between the semicolons, its type first.
unsafe fn record_fields(
    op: &str,
    table: *const SidereonNtripSourcetable,
    record_index: usize,
) -> Result<Vec<String>, SidereonStatus> {
    let records = &require_ref(table, op, "table")?.inner.records;
    let Some(record) = records.get(record_index) else {
        return Err(extra_invalid_arg(
            op,
            format!("record_index {record_index} of {} records", records.len()),
        ));
    };
    let text = Sourcetable {
        records: vec![record.clone()],
    }
    .to_text()
    .map_err(|error| map_ntrip_error(op, error))?;
    let line = text.lines().next().unwrap_or_default();
    Ok(line.split(';').map(str::to_owned).collect())
}

/// Count the texts of a record between its semicolons, the type included.
///
/// Safety: table is live; out_count is writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ntrip_sourcetable_record_field_count(
    table: *const SidereonNtripSourcetable,
    record_index: usize,
    out_count: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ntrip_sourcetable_record_field_count";
    clear_outputs!([out_count], [table]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_count, OP, "out_count"));
        *out = c_try!(record_fields(OP, table, record_index)).len();
        SidereonStatus::Ok
    })
}

/// Copy one text of a record of any type in full. Field 0 is the type, such as STR or the
/// tag of an unknown record. The text is the one that sidereon_ntrip_sourcetable_to_text
/// writes: a number is in its shortest form, 40 for 40.0. The text has no NUL. Output uses the variable-length contract
/// documented in the header.
///
/// Safety: table is live; out points to len bytes or is NULL when len is 0; out_written and
/// out_required are writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_ntrip_sourcetable_record_field(
    table: *const SidereonNtripSourcetable,
    record_index: usize,
    field_index: usize,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_ntrip_sourcetable_record_field";
    clear_outputs!([out_written, out_required; out => len], [table]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let fields = c_try!(record_fields(OP, table, record_index));
        let Some(field) = fields.get(field_index) else {
            return extra_invalid_arg(
                OP,
                format!("field_index {field_index} of {} fields", fields.len()),
            );
        };
        write_list(OP, field.as_bytes(), out, len, out_written, out_required)
    })
}
