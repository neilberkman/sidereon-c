//! The area of a broadcast Klobuchar set.

use super::*;
use sidereon_core::positioning::KlobucharArea;

/// The area a broadcast Klobuchar set is for, by the geodetic position of the receiver. The
/// limits belong to the area.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SidereonKlobucharArea {
    /// Least and greatest longitude, degrees.
    pub longitude_deg: [f64; 2],
    /// Least and greatest latitude, degrees.
    pub latitude_deg: [f64; 2],
}

pub(crate) fn klobuchar_area_to_c(area: KlobucharArea) -> SidereonKlobucharArea {
    SidereonKlobucharArea {
        longitude_deg: area.longitude_deg,
        latitude_deg: area.latitude_deg,
    }
}

pub(crate) fn empty_klobuchar_area() -> SidereonKlobucharArea {
    SidereonKlobucharArea {
        longitude_deg: [0.0; 2],
        latitude_deg: [0.0; 2],
    }
}

/// The area of a caller. A limit that is not finite and a least limit above the greatest
/// are refused.
fn klobuchar_area_from_c(
    fn_name: &str,
    arg_name: &str,
    area: &SidereonKlobucharArea,
) -> Result<KlobucharArea, SidereonStatus> {
    for (name, [least, greatest]) in [
        ("longitude_deg", area.longitude_deg),
        ("latitude_deg", area.latitude_deg),
    ] {
        if !(least.is_finite() && greatest.is_finite() && least <= greatest) {
            return Err(extra_invalid_arg(
                fn_name,
                format!("{arg_name}.{name} must be the least and the greatest value, finite"),
            ));
        }
    }
    Ok(KlobucharArea::new(area.longitude_deg, area.latitude_deg))
}

/// Whether a receiver is in the area of a Klobuchar set. An area with a limit that is not
/// finite or with a least limit above the greatest is refused.
///
/// Safety: area and receiver must point to their structures; out_contains must be writable.
#[no_mangle]
pub unsafe extern "C" fn sidereon_klobuchar_area_contains(
    area: *const SidereonKlobucharArea,
    receiver: *const SidereonGeodetic,
    out_contains: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_klobuchar_area_contains";
    clear_outputs!([out_contains], [area, receiver]);
    ffi_boundary(OP, SidereonStatus::Panic, || {
        let out = c_try!(require_out(out_contains, OP, "out_contains"));
        let area = c_try!(require_ref(area, OP, "area"));
        let area = c_try!(klobuchar_area_from_c(OP, "area", area));
        let receiver = c_try!(require_ref(receiver, OP, "receiver"));
        let receiver =
            c_try!(
                Wgs84Geodetic::new(receiver.lat_rad, receiver.lon_rad, receiver.height_m)
                    .map_err(|err| extra_invalid_arg(OP, format!("receiver: {err}")))
            );
        *out = area.contains(receiver);
        SidereonStatus::Ok
    })
}
