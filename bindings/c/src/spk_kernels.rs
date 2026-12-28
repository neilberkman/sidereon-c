//! The directory of an SPK kernel, single segments, inertial frames and several kernels
//! together.

use super::*;
use crate::body_frames::daf_file_record_to_c;
use crate::engine_error::engine_error_operation_boundary;
use crate::geometry_source::write_list;
use crate::spk::{map_spk_error, spk_state_to_c};
use sidereon_core::astro::spk::{
    self as core_spk, DafByteOrder, SpkError, SpkKernels, SpkSegmentDescriptor, SpkStateVector,
};

/// Descriptor of one SPK segment from the DAF summary records.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonSpkSegmentDescriptor {
    /// Null-terminated segment name.
    pub name: [c_char; SIDEREON_PCK_NAME_C_BYTES],
    /// Start of the coverage, TDB seconds past J2000.
    pub start_et: f64,
    /// End of the coverage, TDB seconds past J2000.
    pub stop_et: f64,
    /// NAIF target body identifier.
    pub target: i32,
    /// NAIF center body identifier.
    pub center: i32,
    /// NAIF reference frame identifier.
    pub frame: i32,
    /// SPK data type.
    pub data_type: i32,
    /// One-based DAF address of the first data word.
    pub start_address: i32,
    /// One-based DAF address of the last data word.
    pub end_address: i32,
}

/// Copy the metadata of the DAF file record of a kernel.
///
/// Safety: spk is a live handle; out_record points to a SidereonDafFileRecord.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_file_record(
    spk: *const SidereonSpk,
    out_record: *mut SidereonDafFileRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_file_record";
    clear_outputs!([out_record], [spk]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_record, OP, "out_record"));
        let spk = c_try!(require_ref(spk, OP, "spk"));
        *out = daf_file_record_to_c(spk.inner.file_record());
        SidereonStatus::Ok
    })
}

/// Copy the segment descriptors of a kernel in the order of the file. Variable-length output
/// contract.
///
/// Safety: spk is a live handle; out points to len entries or is NULL when len is 0;
/// out_written and out_required point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_segments(
    spk: *const SidereonSpk,
    out: *mut SidereonSpkSegmentDescriptor,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_segments";
    clear_outputs!([out_written, out_required; out => len], [spk]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let spk = c_try!(require_ref(spk, OP, "spk"));
        let rows: Vec<_> = spk
            .inner
            .segments()
            .iter()
            .map(|segment| SidereonSpkSegmentDescriptor {
                name: fixed_c_chars::<SIDEREON_PCK_NAME_C_BYTES>(&segment.name),
                start_et: segment.start_et,
                stop_et: segment.stop_et,
                target: segment.target,
                center: segment.center,
                frame: segment.frame,
                data_type: segment.data_type,
                start_address: segment.start_address,
                end_address: segment.end_address,
            })
            .collect();
        write_list(OP, &rows, out, len, out_written, out_required)
    })
}

type Evaluate =
    fn(&[u8], DafByteOrder, &SpkSegmentDescriptor, f64) -> Result<SpkStateVector, SpkError>;

fn evaluator(data_type: i32) -> Option<Evaluate> {
    Some(match data_type {
        1 => core_spk::evaluate_type1_state,
        2 => core_spk::evaluate_type2_state,
        3 => core_spk::evaluate_type3_state,
        5 => core_spk::evaluate_type5_state,
        8 => core_spk::evaluate_type8_state,
        9 => core_spk::evaluate_type9_state,
        12 => core_spk::evaluate_type12_state,
        13 => core_spk::evaluate_type13_state,
        14 => core_spk::evaluate_type14_state,
        15 => core_spk::evaluate_type15_state,
        17 => core_spk::evaluate_type17_state,
        18 => core_spk::evaluate_type18_state,
        19 => core_spk::evaluate_type19_state,
        21 => core_spk::evaluate_type21_state,
        _ => return None,
    })
}

/// Evaluate one segment of a kernel at et_tdb_s, TDB seconds past J2000. data are the bytes
/// of the whole kernel, byte_order is the SidereonDafByteOrder of its file record, and
/// segment is a descriptor of sidereon_spk_segments; its name is not read. The state is that
/// of the target of the segment relative to its center in its frame. The data types are
/// those of sidereon_spk_state; another one is refused.
///
/// Safety: data points to len bytes; segment points to its structure; out_state points to a
/// SidereonSpkState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_segment_state(
    data: *const u8,
    len: usize,
    byte_order: u32,
    segment: *const SidereonSpkSegmentDescriptor,
    et_tdb_s: f64,
    out_state: *mut SidereonSpkState,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_segment_state";
    clear_outputs!([out_state], [data => len, segment]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_state, OP, "out_state"));
        let bytes = c_try!(require_slice(data, len, OP, "data"));
        let byte_order = match byte_order {
            code if code == SidereonDafByteOrder::LittleEndian as u32 => DafByteOrder::LittleEndian,
            code if code == SidereonDafByteOrder::BigEndian as u32 => DafByteOrder::BigEndian,
            code => return extra_invalid_arg(OP, format!("invalid byte_order {code}")),
        };
        let segment = c_try!(require_ref(segment, OP, "segment"));
        let Some(evaluate) = evaluator(segment.data_type) else {
            return extra_invalid_arg(
                OP,
                format!("segment->data_type {} is not supported", segment.data_type),
            );
        };
        let descriptor = SpkSegmentDescriptor {
            name: String::new(),
            start_et: segment.start_et,
            stop_et: segment.stop_et,
            target: segment.target,
            center: segment.center,
            frame: segment.frame,
            data_type: segment.data_type,
            start_address: segment.start_address,
            end_address: segment.end_address,
        };
        let state = c_try!(evaluate(bytes, byte_order, &descriptor, et_tdb_s)
            .map_err(|error| map_spk_error(OP, error)));
        *out = SidereonSpkState {
            target: segment.target,
            center: segment.center,
            position_km: state.position_km,
            velocity_km_s: state.velocity_km_s,
            frame: segment.frame,
        };
        SidereonStatus::Ok
    })
}

/// Copy the name of a NAIF inertial frame, 1 to 21, as text without a terminator. Another
/// frame is refused. Variable-length output contract.
///
/// Safety: out points to len bytes or is NULL when len is 0; out_written and out_required
/// point to size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_inertial_frame_name(
    frame: i32,
    out: *mut u8,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_inertial_frame_name";
    clear_outputs!([out_written, out_required; out => len], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let Some(name) = core_spk::inertial_frame_name(frame) else {
            return extra_invalid_arg(OP, format!("frame {frame} is not an inertial frame"));
        };
        write_list(OP, name.as_bytes(), out, len, out_written, out_required)
    })
}

/// Rotation matrix from one NAIF inertial frame to another, 1 to 21, row-major in out_matrix
/// (9 doubles).
///
/// Safety: out_matrix points to 9 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_inertial_frame_rotation(
    from: i32,
    to: i32,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_inertial_frame_rotation";
    clear_outputs!([out_matrix => 9], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(require_out(out_matrix, OP, "out_matrix"));
        let matrix =
            c_try!(core_spk::inertial_frame_rotation(from, to)
                .map_err(|error| map_spk_error(OP, error)));
        copy_flat9(out_matrix, matrix);
        SidereonStatus::Ok
    })
}

/// Several SPK kernels with their order of loading. Opaque to C. Release with
/// sidereon_spk_kernels_free.
pub struct SidereonSpkKernels {
    inner: SpkKernels,
}

/// Make an empty set of kernels.
///
/// Safety: out_kernels points to storage for a SidereonSpkKernels*.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_kernels_new(
    out_kernels: *mut *mut SidereonSpkKernels,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_kernels_new";
    clear_outputs!([out_kernels], []);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_kernels, OP, "out_kernels"));
        write_boxed_handle(
            out,
            SidereonSpkKernels {
                inner: SpkKernels::new(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Release a set of kernels. NULL is a no-op.
///
/// Safety: kernels is NULL or a live handle that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_kernels_free(kernels: *mut SidereonSpkKernels) {
    ffi_boundary("sidereon_spk_kernels_free", (), || free_boxed(kernels));
}

/// Add a copy of a kernel. It takes precedence over the kernels before it. The caller keeps
/// spk.
///
/// Safety: kernels and spk are live handles; no other thread uses kernels.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_kernels_push(
    kernels: *mut SidereonSpkKernels,
    spk: *const SidereonSpk,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_kernels_push";
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let kernels = c_try!(require_mut(kernels, OP, "kernels"));
        let spk = c_try!(require_ref(spk, OP, "spk"));
        kernels.inner.push(spk.inner.clone());
        SidereonStatus::Ok
    })
}

/// Read a kernel from bytes and add it, as sidereon_spk_kernels_push. A kernel that cannot be
/// read leaves the set as it is.
///
/// Safety: kernels is a live handle that no other thread uses; data points to len bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_kernels_push_bytes(
    kernels: *mut SidereonSpkKernels,
    data: *const u8,
    len: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_kernels_push_bytes";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let kernels = c_try!(require_mut(kernels, OP, "kernels"));
        let bytes = c_try!(require_slice(data, len, OP, "data"));
        c_try!(kernels
            .inner
            .push_bytes(bytes)
            .map_err(|error| map_spk_error(OP, error)));
        SidereonStatus::Ok
    })
}

/// Read a kernel from a file and add it, as sidereon_spk_kernels_push. A kernel that cannot
/// be read leaves the set as it is.
///
/// Safety: kernels is a live handle that no other thread uses; path is null-terminated UTF-8.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_kernels_load(
    kernels: *mut SidereonSpkKernels,
    path: *const c_char,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_kernels_load";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let kernels = c_try!(require_mut(kernels, OP, "kernels"));
        let path = c_try!(parse_c_string(OP, "path", path));
        c_try!(kernels
            .inner
            .load(&path)
            .map_err(|error| map_spk_error(OP, error)));
        SidereonStatus::Ok
    })
}

/// Number of kernels of a set.
///
/// Safety: kernels is a live handle; out_len points to a size_t.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_kernels_len(
    kernels: *const SidereonSpkKernels,
    out_len: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_kernels_len";
    clear_outputs!([out_len], [kernels]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_len, OP, "out_len"));
        *out = c_try!(require_ref(kernels, OP, "kernels")).inner.len();
        SidereonStatus::Ok
    })
}

/// State of a body relative to another from all kernels of a set, as sidereon_spk_state from
/// one. Segments of different kernels are joined, and of two segments for one body and time
/// that of the later kernel is used.
///
/// Safety: kernels is a live handle; out_state points to a SidereonSpkState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_kernels_state(
    kernels: *const SidereonSpkKernels,
    target: i32,
    center: i32,
    et_tdb_s: f64,
    out_state: *mut SidereonSpkState,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_kernels_state";
    clear_outputs!([out_state], [kernels]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_state, OP, "out_state"));
        let kernels = c_try!(require_ref(kernels, OP, "kernels"));
        *out = spk_state_to_c(c_try!(kernels
            .inner
            .spk_state(target, center, et_tdb_s)
            .map_err(|error| map_spk_error(OP, error))));
        SidereonStatus::Ok
    })
}

/// The state of sidereon_spk_kernels_state in a stated NAIF frame, as
/// sidereon_spk_state_in_frame.
///
/// Safety: kernels is a live handle; out_state points to a SidereonSpkState.
#[no_mangle]
pub unsafe extern "C" fn sidereon_spk_kernels_state_in_frame(
    kernels: *const SidereonSpkKernels,
    target: i32,
    center: i32,
    et_tdb_s: f64,
    frame: i32,
    out_state: *mut SidereonSpkState,
) -> SidereonStatus {
    const OP: &str = "sidereon_spk_kernels_state_in_frame";
    clear_outputs!([out_state], [kernels]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_state, OP, "out_state"));
        let kernels = c_try!(require_ref(kernels, OP, "kernels"));
        *out = spk_state_to_c(c_try!(kernels
            .inner
            .spk_state_in_frame(target, center, et_tdb_s, frame)
            .map_err(|error| map_spk_error(OP, error))));
        SidereonStatus::Ok
    })
}
