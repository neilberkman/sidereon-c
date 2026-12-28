//! Messages through JSON and back, and the numbers of their parts.

use super::*;
use crate::cdm::*;
use crate::covariance::SidereonCovarianceMatrix6;
use crate::message_records::*;
use crate::oem::*;
use crate::opm::*;
use crate::source_positioning_tests::last_message;
use std::mem::MaybeUninit;

const CDM: &str = include_str!("../tests/fixtures/cdm/ccsds_example2.kvn");

const OEM: &str = "CCSDS_OEM_VERS = 2.0
COMMENT a header
CREATION_DATE = 2019-11-04T17:22:31
ORIGINATOR = SIDEREON
META_START
OBJECT_NAME = SAMPLE
OBJECT_ID = 1996-062A
CENTER_NAME = EARTH
REF_FRAME = EME2000
TIME_SYSTEM = UTC
START_TIME = 2019-12-18T12:00:00.331
STOP_TIME = 2019-12-18T12:01:00.331
META_STOP
2019-12-18T12:00:00.331 2789.619 -280.045 -1746.755 4.73372 -2.49586 -1.04195 0.008 0.001 -0.159
2019-12-18T12:01:00.331 2783.419 -308.143 -1877.071 5.18604 -2.42124 -1.99608
COVARIANCE_START
EPOCH = 2019-12-18T12:00:00.331
COV_REF_FRAME = RTN
3.3313494e-04
4.6189273e-04 6.7824216e-04
-3.0700078e-04 -4.2212341e-04 3.2319319e-04
-3.3493650e-07 -4.6860842e-07 2.4849495e-07 4.2960228e-10
-2.2118325e-07 -2.8641868e-07 1.7980986e-07 2.6088992e-10 1.7675147e-10
-3.0413460e-07 -4.9894969e-07 3.5403109e-07 1.8692631e-10 1.0088625e-10 6.2244443e-10
COVARIANCE_STOP
";

const OPM: &str = "CCSDS_OPM_VERS = 2.0
CREATION_DATE = 2000-06-03T05:33:00.000
ORIGINATOR = SIDEREON
OBJECT_NAME = SAMPLE
OBJECT_ID = 1998-999A
CENTER_NAME = EARTH
REF_FRAME = ITRF1997
TIME_SYSTEM = UTC
EPOCH = 2006-06-03T00:00:00.000
X = 6503.514
Y = 1239.647
Z = -717.490
X_DOT = -0.873160
Y_DOT = 8.740420
Z_DOT = -4.191076
SEMI_MAJOR_AXIS = 41399.5123
ECCENTRICITY = 0.020842611
INCLINATION = 0.117746
RA_OF_ASC_NODE = 17.604721
ARG_OF_PERICENTER = 218.242943
TRUE_ANOMALY = 41.922339
GM = 398600.4415
MASS = 3000
MAN_EPOCH_IGNITION = 2000-06-03T04:23:00
MAN_DURATION = 60
MAN_DELTA_MASS = -1.5
MAN_REF_FRAME = RTN
MAN_DV_1 = 0.001
MAN_DV_2 = 0
MAN_DV_3 = 0.1
USER_DEFINED_NOTE = own text
";

type Parse<H> = unsafe extern "C" fn(*const u8, usize, *mut *mut H) -> SidereonStatus;
type Text<H> =
    unsafe extern "C" fn(*const H, *mut u8, usize, *mut usize, *mut usize) -> SidereonStatus;

unsafe fn parse<H>(call: Parse<H>, text: &str) -> *mut H {
    let mut handle = ptr::null_mut();
    let status = call(text.as_ptr(), text.len(), &mut handle);
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
    handle
}

unsafe fn text<H>(call: Text<H>, handle: *const H) -> String {
    let (mut written, mut required) = (0, 0);
    assert_eq!(
        call(handle, ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok,
        "{}",
        last_message()
    );
    let mut bytes = vec![0; required];
    assert_eq!(
        call(
            handle,
            bytes.as_mut_ptr(),
            required,
            &mut written,
            &mut required
        ),
        SidereonStatus::Ok
    );
    String::from_utf8(bytes).expect("UTF-8")
}

#[track_caller]
fn refused<H>(call: Parse<H>, text: &str, part: &str) {
    let mut handle = ptr::null_mut();
    let status = unsafe { call(text.as_ptr(), text.len(), &mut handle) };
    assert_eq!(status, SidereonStatus::InvalidArgument);
    assert!(handle.is_null());
    assert!(last_message().contains(part), "{}", last_message());
}

#[test]
fn a_message_through_json_is_the_same_message() {
    unsafe {
        let cdm = parse(sidereon_cdm_parse_kvn, CDM);
        let json = text(sidereon_cdm_snapshot_json, cdm);
        let back = parse(sidereon_cdm_from_snapshot_json, &json);
        assert_eq!((*back).inner, (*cdm).inner);
        assert_eq!(
            text(sidereon_cdm_to_kvn, back),
            text(sidereon_cdm_to_kvn, cdm)
        );
        sidereon_cdm_free(back);
        sidereon_cdm_free(cdm);

        let oem = parse(sidereon_oem_parse_kvn, OEM);
        let json = text(sidereon_oem_snapshot_json, oem);
        let back = parse(sidereon_oem_from_snapshot_json, &json);
        assert_eq!((*back).inner, (*oem).inner);
        assert_eq!(
            text(sidereon_oem_to_xml, back),
            text(sidereon_oem_to_xml, oem)
        );
        sidereon_oem_free(back);
        sidereon_oem_free(oem);

        let opm = parse(sidereon_opm_parse_kvn, OPM);
        let json = text(sidereon_opm_snapshot_json, opm);
        let value: serde_json::Value = serde_json::from_str(&json).expect("JSON");
        assert_eq!(value["keplerian"]["anomaly"]["true"], 41.922339);
        assert_eq!(value["spacecraft"]["drag_coeff"], serde_json::Value::Null);
        assert_eq!(value["maneuvers"][0]["dv_km_s"][2], 0.1);
        let back = parse(sidereon_opm_from_snapshot_json, &json);
        assert_eq!((*back).inner, (*opm).inner);
        sidereon_opm_free(back);
        sidereon_opm_free(opm);
    }
}

/// Only the items that every message has need to be stated.
#[test]
fn a_message_of_own_values_is_written_and_checked() {
    let own = r#"{"ccsds_opm_vers": "2.0", "creation_date": "2024-01-01T00:00:00",
        "originator": "OWN",
        "metadata": {"object_name": "A", "object_id": "2024-001A", "center_name": "EARTH",
                     "ref_frame": "GCRF", "time_system": "UTC"},
        "state": {"epoch": "2024-01-01T00:00:00", "position_km": [7000.1, 0.1, 0.3],
                  "velocity_km_s": [0.0, 7.5, 0.0]}}"#;
    unsafe {
        let opm = parse(sidereon_opm_from_snapshot_json, own);
        let kvn = text(sidereon_opm_to_kvn, opm);
        let read = parse(sidereon_opm_parse_kvn, &kvn);
        assert_eq!((*read).inner.state.position_km, [7000.1, 0.1, 0.3]);
        sidereon_opm_free(read);
        sidereon_opm_free(opm);
    }
    refused(
        sidereon_opm_from_snapshot_json,
        &own.replace("\"originator\"", "\"originater\""),
        "originater",
    );
    refused(
        sidereon_opm_from_snapshot_json,
        &own.replace("\"ref_frame\": \"GCRF\", ", ""),
        "ref_frame",
    );
    refused(
        sidereon_opm_from_snapshot_json,
        &own.replace("7000.1", "1e999"),
        "message JSON",
    );
    // Both forms of the message drop a space at the end.
    refused(
        sidereon_opm_from_snapshot_json,
        &own.replace("\"OWN\"", "\"OWN \""),
        "ORIGINATOR",
    );
    refused(sidereon_oem_from_snapshot_json, "[]", "message JSON");
    refused(sidereon_cdm_from_snapshot_json, "{}", "object1");
}

#[test]
fn the_numbers_of_a_message_are_those_of_its_text() {
    unsafe {
        let cdm = parse(sidereon_cdm_parse_kvn, CDM);
        let mut relative = MaybeUninit::uninit();
        assert_eq!(
            sidereon_cdm_relative_state(cdm, relative.as_mut_ptr()),
            SidereonStatus::Ok
        );
        let relative = relative.assume_init();
        let core = &(*cdm).inner;
        assert_eq!(Some(relative.miss_distance_m), core.miss_distance_m);
        assert_eq!(
            relative.position_rtn_m.map(Some),
            core.relative_position_rtn_m
        );
        assert_eq!(
            relative.velocity_rtn_m_s.map(Some),
            core.relative_velocity_rtn_m_s
        );
        sidereon_cdm_free(cdm);

        let oem = parse(sidereon_oem_parse_kvn, OEM);
        let (mut written, mut required) = (0, 0);
        let mut states = [MaybeUninit::<SidereonOrbitMessageState>::uninit(); 2];
        assert_eq!(
            sidereon_oem_segment_states(
                oem,
                0,
                states.as_mut_ptr().cast(),
                2,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!((written, required), (2, 2));
        let states = states.map(|state| state.assume_init());
        assert_eq!(states[0].position_km, [2789.619, -280.045, -1746.755]);
        assert_eq!(states[0].acceleration_km_s2, [0.008, 0.001, -0.159]);
        assert!(states[0].has_acceleration && !states[1].has_acceleration);
        let mut covariance = SidereonCovarianceMatrix6 {
            values: [[0.0; 6]; 6],
        };
        assert_eq!(
            sidereon_oem_segment_covariances(
                oem,
                0,
                &mut covariance,
                1,
                &mut written,
                &mut required
            ),
            SidereonStatus::Ok
        );
        assert_eq!(covariance.values[1][0], 4.6189273e-04);
        assert_eq!(covariance.values[0][1], 4.6189273e-04);
        assert_eq!(covariance.values[5][5], 6.2244443e-10);
        assert_eq!(
            sidereon_oem_segment_states(oem, 1, ptr::null_mut(), 0, &mut written, &mut required),
            SidereonStatus::InvalidArgument
        );
        sidereon_oem_free(oem);

        let opm = parse(sidereon_opm_parse_kvn, OPM);
        let mut state = MaybeUninit::uninit();
        assert_eq!(
            sidereon_opm_state(opm, state.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(
            state.assume_init().velocity_km_s,
            [-0.873160, 8.740420, -4.191076]
        );
        let mut present = true;
        assert_eq!(
            sidereon_opm_covariance(opm, &mut present, &mut covariance),
            SidereonStatus::Ok
        );
        assert!(!present);
        assert_eq!(covariance.values, [[0.0; 6]; 6]);
        sidereon_opm_free(opm);
    }
}
