//! The parts of an SPK kernel against its states, and several kernels together.

use super::*;
use crate::source_positioning_tests::last_message;
use crate::spk::*;
use crate::spk_kernels::*;
use std::mem::MaybeUninit;

const PLANETS: &[u8] = include_bytes!("../tests/fixtures/body_frames/moon_mars_de440s_excerpt.bsp");
const EROS: &[u8] = include_bytes!("../tests/fixtures/spk/horizons_eros_type21.bsp");
const LITTLE: &[u8] = include_bytes!("../tests/fixtures/spk/segment_types.bsp");
const BIG: &[u8] = include_bytes!("../tests/fixtures/spk/segment_types_big.bsp");

fn ok(status: SidereonStatus) {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
}

fn filled<T>(call: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    ok(call(out.as_mut_ptr()));
    unsafe { out.assume_init() }
}

fn load(bytes: &[u8]) -> *mut SidereonSpk {
    filled(|out| unsafe { sidereon_spk_load(bytes.as_ptr(), bytes.len(), out) })
}

fn segments(spk: *const SidereonSpk) -> Vec<SidereonSpkSegmentDescriptor> {
    let (mut written, mut required) = (0, 0);
    unsafe {
        ok(sidereon_spk_segments(
            spk,
            ptr::null_mut(),
            0,
            &mut written,
            &mut required,
        ));
        let mut rows = Vec::with_capacity(required);
        ok(sidereon_spk_segments(
            spk,
            rows.as_mut_ptr(),
            required,
            &mut written,
            &mut required,
        ));
        rows.set_len(written);
        rows
    }
}

fn state_bits(state: &SidereonSpkState) -> [u64; 6] {
    let [x, y, z] = state.position_km;
    let [u, v, w] = state.velocity_km_s;
    [x, y, z, u, v, w].map(f64::to_bits)
}

#[test]
fn every_segment_gives_the_state_of_its_kernel() {
    let mut types = std::collections::BTreeSet::new();
    for bytes in [PLANETS, EROS, LITTLE, BIG] {
        let spk = load(bytes);
        unsafe {
            let record: SidereonDafFileRecord = filled(|out| sidereon_spk_file_record(spk, out));
            assert_eq!(CStr::from_ptr(record.id_word.as_ptr()), c"DAF/SPK");
            let mut found = 0;
            let rows = segments(spk);
            for row in &rows {
                let et = 0.5 * (row.start_et + row.stop_et);
                let state = filled(|out| {
                    sidereon_spk_segment_state(
                        bytes.as_ptr(),
                        bytes.len(),
                        record.byte_order,
                        row,
                        et,
                        out,
                    )
                });
                assert_eq!(
                    (state.target, state.center, state.frame),
                    (row.target, row.center, row.frame)
                );
                // A later segment for the same bodies takes precedence in the kernel.
                let last = rows
                    .iter()
                    .rfind(|other| {
                        other.target == row.target && (other.start_et..=other.stop_et).contains(&et)
                    })
                    .expect("the segment itself");
                if last.start_address == row.start_address {
                    let whole =
                        filled(|out| sidereon_spk_state(spk, row.target, row.center, et, out));
                    assert_eq!(state_bits(&state), state_bits(&whole));
                    found += 1;
                }
                types.insert(row.data_type);
            }
            assert!(found > 0);
            let mut refused = MaybeUninit::<SidereonSpkState>::zeroed();
            let mut call = |row: &SidereonSpkSegmentDescriptor, order, et| {
                sidereon_spk_segment_state(
                    bytes.as_ptr(),
                    bytes.len(),
                    order,
                    row,
                    et,
                    refused.as_mut_ptr(),
                )
            };
            let unknown = SidereonSpkSegmentDescriptor {
                data_type: 4,
                ..rows[0]
            };
            assert_eq!(
                call(&unknown, record.byte_order, rows[0].start_et),
                SidereonStatus::InvalidArgument
            );
            assert_eq!(
                call(&rows[0], 9, rows[0].start_et),
                SidereonStatus::InvalidArgument
            );
            assert_ne!(
                call(&rows[0], record.byte_order, rows[0].stop_et + 1.0e9),
                SidereonStatus::Ok
            );
            sidereon_spk_free(spk);
        }
    }
    let all = [1, 2, 5, 8, 9, 12, 13, 14, 15, 17, 18, 19, 21];
    assert_eq!(types.into_iter().collect::<Vec<_>>(), all);
}

#[test]
fn inertial_frames_have_names_and_rotations() {
    let mut name = [0_u8; 32];
    let (mut written, mut required) = (0, 0);
    unsafe {
        ok(sidereon_spk_inertial_frame_name(
            1,
            name.as_mut_ptr(),
            name.len(),
            &mut written,
            &mut required,
        ));
        assert_eq!(&name[..written], b"J2000");
        assert_eq!(
            sidereon_spk_inertial_frame_name(
                22,
                name.as_mut_ptr(),
                name.len(),
                &mut written,
                &mut required
            ),
            SidereonStatus::InvalidArgument
        );
        // From the equator to the ecliptic of J2000, by 84381.448 arcseconds.
        let mut matrix = [9.0; 9];
        ok(sidereon_spk_inertial_frame_rotation(
            1,
            17,
            matrix.as_mut_ptr(),
        ));
        let obliquity = (84_381.448_f64 / 3_600.0).to_radians();
        assert!((matrix[4] - obliquity.cos()).abs() < 1.0e-15);
        assert!((matrix[5] - obliquity.sin()).abs() < 1.0e-15);
        assert_ne!(
            sidereon_spk_inertial_frame_rotation(1, 22, matrix.as_mut_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(matrix, [0.0; 9]);
    }
}

#[test]
fn kernels_together_join_their_segments() {
    let (planets, eros) = (load(PLANETS), load(EROS));
    let kernels = filled(|out| unsafe { sidereon_spk_kernels_new(out) });
    let mars_et = 755_000_000.5;
    unsafe {
        let mut refused = MaybeUninit::<SidereonSpkState>::zeroed();
        assert_ne!(
            sidereon_spk_kernels_state(kernels, 4, 0, mars_et, refused.as_mut_ptr()),
            SidereonStatus::Ok
        );
        ok(sidereon_spk_kernels_push(kernels, eros));
        ok(sidereon_spk_kernels_push_bytes(
            kernels,
            PLANETS.as_ptr(),
            PLANETS.len(),
        ));
        assert_eq!(
            sidereon_spk_kernels_push_bytes(kernels, b"no kernel".as_ptr(), 9),
            SidereonStatus::InvalidArgument
        );
        assert_ne!(
            sidereon_spk_kernels_load(kernels, c"no such file.bsp".as_ptr()),
            SidereonStatus::Ok
        );
        assert_eq!(filled(|out| sidereon_spk_kernels_len(kernels, out)), 2);
        for (single, target, center, et) in [
            (planets, 4, 0, mars_et),
            (eros, 20_000_433, 10, 757_339_200.0),
        ] {
            let expected = filled(|out| sidereon_spk_state(single, target, center, et, out));
            let found = filled(|out| sidereon_spk_kernels_state(kernels, target, center, et, out));
            assert_eq!(state_bits(&found), state_bits(&expected));
            let expected =
                filled(|out| sidereon_spk_state_in_frame(single, target, center, et, 17, out));
            let found = filled(|out| {
                sidereon_spk_kernels_state_in_frame(kernels, target, center, et, 17, out)
            });
            assert_eq!(found.frame, 17);
            assert_eq!(state_bits(&found), state_bits(&expected));
        }
        sidereon_spk_free(planets);
        sidereon_spk_free(eros);
        ok(sidereon_spk_kernels_state(
            kernels,
            4,
            0,
            mars_et,
            refused.as_mut_ptr(),
        ));
        sidereon_spk_kernels_free(kernels);
        sidereon_spk_kernels_free(ptr::null_mut());
    }
}
