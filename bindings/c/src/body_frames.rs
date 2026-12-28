use super::*;
use crate::engine_error::{
    engine_error_operation_boundary, engine_f64, record_engine_error, SidereonEngineErrorFamily,
};
use crate::spk::{spk_error_status, spk_error_value, SidereonSpk};
use serde_json::{json, Value};
use sidereon_core::astro::body_frames as bf;
use sidereon_core::astro::spk::{DafByteOrder, SpkKernels};

/// NAIF integer body identifier for the Moon (`301`).
pub const SIDEREON_NAIF_MOON_ID: i32 = 301;

/// IAU 2015 / `pck00011.tpc` mean lunar radius in kilometres (`1737.4`).
pub const SIDEREON_MOON_MEAN_RADIUS_KM: f64 = 1_737.4;

/// NAIF binary PCK frame ID for `MOON_PA_DE421` (`31006`).
pub const SIDEREON_MOON_PA_DE421_FRAME_ID: i32 = 31_006;

/// NAIF fixed-offset frame ID for `MOON_ME_DE421` (`31007`).
pub const SIDEREON_MOON_ME_DE421_FRAME_ID: i32 = 31_007;

/// NAIF binary PCK frame ID for `MOON_PA_DE440` (`31008`).
pub const SIDEREON_MOON_PA_DE440_FRAME_ID: i32 = 31_008;

/// NAIF fixed-offset frame ID for `MOON_ME_DE440_ME421` (`31009`).
pub const SIDEREON_MOON_ME_DE440_ME421_FRAME_ID: i32 = 31_009;

/// ABI version constant for [`SidereonBodyObserveOptionsV1`].
pub const SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI: u32 = 1;

/// Number of natural bodies in [`SidereonIauBody`] (`61`).
pub const SIDEREON_IAU_BODY_COUNT: usize = 61;

const _: () = {
    assert!(SIDEREON_NAIF_MOON_ID == bf::NAIF_MOON_ID);
    assert!(SIDEREON_MOON_MEAN_RADIUS_KM.to_bits() == bf::MOON_MEAN_RADIUS_KM.to_bits());
    assert!(SIDEREON_MOON_PA_DE421_FRAME_ID == bf::MOON_PA_DE421_FRAME_ID);
    assert!(SIDEREON_MOON_ME_DE421_FRAME_ID == bf::MOON_ME_DE421_FRAME_ID);
    assert!(SIDEREON_MOON_PA_DE440_FRAME_ID == bf::MOON_PA_DE440_FRAME_ID);
    assert!(SIDEREON_MOON_ME_DE440_ME421_FRAME_ID == bf::MOON_ME_DE440_ME421_FRAME_ID);
    assert!(SIDEREON_IAU_BODY_COUNT == bf::IauBody::ALL.len());
};

/// Fixed-capacity C string buffer for IAU body and frame names.
pub const SIDEREON_BODY_NAME_C_BYTES: usize = 32;

/// Fixed-capacity C string buffer for DAF/PCK internal and segment names.
pub const SIDEREON_PCK_NAME_C_BYTES: usize = 64;

/// Fixed-capacity C string buffer for 8-byte DAF header words.
pub const SIDEREON_PCK_WORD_C_BYTES: usize = 16;

/// Natural body with an IAU WGCCRE 2015 rotational model from `pck00011.tpc`.
/// Mirrors `sidereon_core::astro::body_frames::IauBody`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonIauBody {
    /// Sun (NAIF 10).
    Sun = 0,
    /// Mercury (NAIF 199).
    Mercury = 1,
    /// Venus (NAIF 299).
    Venus = 2,
    /// Moon (NAIF 301).
    Moon = 3,
    /// Earth (NAIF 399; low-accuracy IAU 2009 model).
    Earth = 4,
    /// Phobos (NAIF 401).
    Phobos = 5,
    /// Deimos (NAIF 402).
    Deimos = 6,
    /// Mars (NAIF 499).
    Mars = 7,
    /// Io (NAIF 501).
    Io = 8,
    /// Europa (NAIF 502).
    Europa = 9,
    /// Ganymede (NAIF 503).
    Ganymede = 10,
    /// Callisto (NAIF 504).
    Callisto = 11,
    /// Amalthea (NAIF 505).
    Amalthea = 12,
    /// Thebe (NAIF 514).
    Thebe = 13,
    /// Adrastea (NAIF 515).
    Adrastea = 14,
    /// Metis (NAIF 516).
    Metis = 15,
    /// Jupiter (NAIF 599).
    Jupiter = 16,
    /// Mimas (NAIF 601).
    Mimas = 17,
    /// Enceladus (NAIF 602).
    Enceladus = 18,
    /// Tethys (NAIF 603).
    Tethys = 19,
    /// Dione (NAIF 604).
    Dione = 20,
    /// Rhea (NAIF 605).
    Rhea = 21,
    /// Titan (NAIF 606).
    Titan = 22,
    /// Iapetus (NAIF 608).
    Iapetus = 23,
    /// Phoebe (NAIF 609).
    Phoebe = 24,
    /// Janus (NAIF 610).
    Janus = 25,
    /// Epimetheus (NAIF 611).
    Epimetheus = 26,
    /// Helene (NAIF 612).
    Helene = 27,
    /// Telesto (NAIF 613).
    Telesto = 28,
    /// Calypso (NAIF 614).
    Calypso = 29,
    /// Atlas (NAIF 615).
    Atlas = 30,
    /// Prometheus (NAIF 616).
    Prometheus = 31,
    /// Pandora (NAIF 617).
    Pandora = 32,
    /// Pan (NAIF 618).
    Pan = 33,
    /// Saturn (NAIF 699).
    Saturn = 34,
    /// Ariel (NAIF 701).
    Ariel = 35,
    /// Umbriel (NAIF 702).
    Umbriel = 36,
    /// Titania (NAIF 703).
    Titania = 37,
    /// Oberon (NAIF 704).
    Oberon = 38,
    /// Miranda (NAIF 705).
    Miranda = 39,
    /// Cordelia (NAIF 706).
    Cordelia = 40,
    /// Ophelia (NAIF 707).
    Ophelia = 41,
    /// Bianca (NAIF 708).
    Bianca = 42,
    /// Cressida (NAIF 709).
    Cressida = 43,
    /// Desdemona (NAIF 710).
    Desdemona = 44,
    /// Juliet (NAIF 711).
    Juliet = 45,
    /// Portia (NAIF 712).
    Portia = 46,
    /// Rosalind (NAIF 713).
    Rosalind = 47,
    /// Belinda (NAIF 714).
    Belinda = 48,
    /// Puck (NAIF 715).
    Puck = 49,
    /// Uranus (NAIF 799).
    Uranus = 50,
    /// Triton (NAIF 801).
    Triton = 51,
    /// Naiad (NAIF 803).
    Naiad = 52,
    /// Thalassa (NAIF 804).
    Thalassa = 53,
    /// Despina (NAIF 805).
    Despina = 54,
    /// Galatea (NAIF 806).
    Galatea = 55,
    /// Larissa (NAIF 807).
    Larissa = 56,
    /// Proteus (NAIF 808).
    Proteus = 57,
    /// Neptune (NAIF 899).
    Neptune = 58,
    /// Charon (NAIF 901).
    Charon = 59,
    /// Pluto (NAIF 999).
    Pluto = 60,
}

/// JPL ephemeris series defining a lunar Principal-Axis / Mean-Earth frame pair.
/// Mirrors `sidereon_core::astro::body_frames::MoonFrameSeries`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonMoonFrameSeries {
    /// JPL DE421 lunar orientation (`MOON_PA_DE421` / `MOON_ME_DE421`).
    De421 = 0,
    /// JPL DE440 lunar orientation (`MOON_PA_DE440` / `MOON_ME_DE440_ME421`).
    De440 = 1,
}

/// Discriminant for [`SidereonBodyFixedFrame`].
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonBodyFixedFrameKind {
    /// IAU WGCCRE 2015 body-fixed frame (`IAU_<BODY>`).
    Iau = 0,
    /// Lunar Principal-Axis (PA) frame for a JPL DE series.
    MoonPa = 1,
    /// Lunar Mean-Earth/Polar-Axis (ME) frame for a JPL DE series.
    MoonMe = 2,
    /// NAIF binary PCK body-fixed frame identified by `(pck_frame_id, body_id)`.
    PckFrame = 3,
}

/// Byte order of numeric words in a NAIF DAF/PCK kernel.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonDafByteOrder {
    /// Little-endian IEEE 754 (`LTL-IEEE`).
    LittleEndian = 0,
    /// Big-endian IEEE 754 (`BIG-IEEE`).
    BigEndian = 1,
}

/// Direction in which planetographic longitude increases.
/// Mirrors `sidereon_core::astro::body_frames::PositiveLongitudeSense`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonPositiveLongitudeSense {
    /// Longitude increases eastward.
    East = 0,
    /// Longitude increases westward.
    West = 1,
}

/// Method for defining the sub-observer point on a reference ellipsoid.
/// Mirrors `sidereon_core::astro::body_frames::SubPointMethod`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SidereonSubPointMethod {
    /// Closest point on the ellipsoid (`NEAR POINT/ELLIPSOID`).
    NearPoint = 0,
    /// Intersection of the observer-to-body-center ray with the ellipsoid
    /// (`INTERCEPT/ELLIPSOID`).
    Intercept = 1,
}

/// Tagged identifier for a non-Earth body-fixed reference frame.
/// Construct via `sidereon_body_fixed_frame_{iau,moon_pa,moon_me,pck}`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SidereonBodyFixedFrame {
    /// Frame variant as `SidereonBodyFixedFrameKind`.
    pub kind: u32,
    /// Body selector as `SidereonIauBody` when `kind == IAU`; must be 0 otherwise.
    pub iau_body: u32,
    /// Lunar series selector as `SidereonMoonFrameSeries` when `kind == MOON_PA`
    /// or `MOON_ME`; must be 0 otherwise.
    pub moon_series: u32,
    /// NAIF binary PCK frame/class ID when `kind == PCK_FRAME` (and populated with
    /// the lunar NAIF frame ID by lunar constructors).
    pub pck_frame_id: i32,
    /// NAIF center body identifier (always populated on output; required for
    /// `PCK_FRAME` and validated against the implied body for IAU and lunar frames).
    pub body_id: i32,
}

/// A Cartesian position in a tagged body-fixed reference frame, in kilometres.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodyFixedPositionKm {
    /// Body-fixed reference frame in which `position_km` is expressed.
    pub frame: SidereonBodyFixedFrame,
    /// Cartesian `[x, y, z]` position in kilometres.
    pub position_km: [f64; 3],
}

/// A Cartesian position and velocity in a tagged body-fixed frame, in km and km/s.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodyFixedStateKm {
    /// Body-fixed reference frame in which this state is expressed.
    pub frame: SidereonBodyFixedFrame,
    /// Cartesian `[x, y, z]` position in kilometres.
    pub position_km: [f64; 3],
    /// Rotating-frame velocity `[vx, vy, vz]` in kilometres per second.
    pub velocity_km_s: [f64; 3],
}

/// A Cartesian position in ICRF/J2000 centered on a specific body, in kilometres.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodyInertialPositionKm {
    /// NAIF integer identifier of the body at the coordinate origin.
    pub center_body_id: i32,
    /// ICRF/J2000 `[x, y, z]` position relative to `center_body_id`, in kilometres.
    pub position_km: [f64; 3],
}

/// A Cartesian state in ICRF/J2000 centered on a specific body, in km and km/s.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodyInertialStateKm {
    /// NAIF integer identifier of the body at the coordinate origin.
    pub center_body_id: i32,
    /// ICRF/J2000 `[x, y, z]` position relative to `center_body_id`, in kilometres.
    pub position_km: [f64; 3],
    /// ICRF/J2000 `[vx, vy, vz]` velocity relative to `center_body_id`, in km/s.
    pub velocity_km_s: [f64; 3],
}

/// Opaque handle to a validated ICRF-to-body-fixed orientation and its time
/// derivative at a TDB epoch. Create with `sidereon_iau_orientation`,
/// `sidereon_iau_orientation_by_naif_id`, `sidereon_binary_pck_orientation`,
/// `sidereon_binary_pck_kernels_orientation`, or `sidereon_moon_*_orientation*`,
/// and release with `sidereon_body_orientation_free`.
pub struct SidereonBodyOrientation {
    pub(crate) inner: bf::BodyOrientation,
}

/// Value snapshot of a [`SidereonBodyOrientation`].
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodyOrientationInfo {
    /// Body-fixed reference frame defined by this orientation.
    pub frame: SidereonBodyFixedFrame,
    /// Evaluation epoch, TDB seconds past J2000.
    pub et_tdb_s: f64,
    /// 3x3 orthogonal rotation matrix mapping ICRF/J2000 vectors to `frame`.
    pub rotation_icrf_to_fixed: [[f64; 3]; 3],
    /// Time derivative `dR/dt` of `rotation_icrf_to_fixed` in `s^-1`.
    pub rotation_rate_icrf_to_fixed: [[f64; 3]; 3],
}

/// Static metadata for an [`SidereonIauBody`] from `pck00011.tpc`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonIauBodyInfo {
    /// Body enum code (`SidereonIauBody`).
    pub body: u32,
    /// NAIF integer body identifier.
    pub naif_id: i32,
    /// Null-terminated human-readable body name (e.g. `"Mars"`).
    pub name: [c_char; SIDEREON_BODY_NAME_C_BYTES],
    /// Null-terminated SPICE body-fixed frame name (e.g. `"IAU_MARS"`).
    pub iau_frame_name: [c_char; SIDEREON_BODY_NAME_C_BYTES],
    /// Reference triaxial semi-axes `[a, b, c]` in kilometres.
    pub radii_km: [f64; 3],
    /// Whether the body rotates in a retrograde sense (`dW/dt < 0`).
    pub is_retrograde: bool,
    /// Standard IAU planetographic positive-longitude sense (`SidereonPositiveLongitudeSense`).
    pub positive_longitude_sense: u32,
    /// Tagged `IAU_<BODY>` frame descriptor.
    pub frame: SidereonBodyFixedFrame,
}

/// Pole right ascension, declination, prime meridian, and their rates for an
/// IAU body at a TDB epoch.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonIauOrientationAngles {
    /// Body evaluated (`SidereonIauBody`).
    pub body: u32,
    /// Evaluation epoch, TDB seconds past J2000.
    pub et_tdb_s: f64,
    /// North pole right ascension (`alpha0`), radians.
    pub pole_ra_rad: f64,
    /// North pole declination (`delta0`), radians.
    pub pole_dec_rad: f64,
    /// Prime meridian angle (`W`), radians, reduced with `d_mod` onto `(-2*pi, 2*pi)`.
    pub prime_meridian_rad: f64,
    /// Time derivative of `alpha0`, radians per second.
    pub pole_ra_rate_rad_s: f64,
    /// Time derivative of `delta0`, radians per second.
    pub pole_dec_rate_rad_s: f64,
    /// Time derivative of `W`, radians per second.
    pub prime_meridian_rate_rad_s: f64,
    /// Pole right ascension wrapped onto `[0, 2*pi)` radians.
    pub pole_ra_0_2pi_rad: f64,
    /// Prime-meridian angle wrapped onto `[0, 2*pi)` radians.
    pub prime_meridian_0_2pi_rad: f64,
}

/// Opaque handle to an in-memory NAIF binary PCK kernel (`.bpc`, DAF/PCK).
/// Create with `sidereon_binary_pck_from_bytes` or `sidereon_binary_pck_load`
/// and release with `sidereon_binary_pck_free`.
pub struct SidereonBinaryPck {
    pub(crate) inner: bf::BinaryPck,
}

/// Opaque handle to a NAIF binary PCK kernel pool queried with `PCKSFS`
/// precedence (later-added kernels override earlier ones). Create with
/// `sidereon_binary_pck_kernels_new` and release with
/// `sidereon_binary_pck_kernels_free`.
pub struct SidereonBinaryPckKernels {
    pub(crate) inner: bf::BinaryPckKernels,
}

/// Parsed metadata from the first DAF/PCK file record.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonDafFileRecord {
    /// Null-terminated DAF identification word (e.g. `"DAF/PCK"`).
    pub id_word: [c_char; SIDEREON_PCK_WORD_C_BYTES],
    /// Null-terminated DAF array type (e.g. `"PCK"`).
    pub file_type: [c_char; SIDEREON_PCK_WORD_C_BYTES],
    /// Number of double-precision summary components (`ND`).
    pub double_components: i32,
    /// Number of integer summary components (`NI`).
    pub integer_components: i32,
    /// Null-terminated DAF internal file name.
    pub internal_name: [c_char; SIDEREON_PCK_NAME_C_BYTES],
    /// One-based record number of the first summary record.
    pub forward_record: i32,
    /// One-based record number of the final summary record.
    pub backward_record: i32,
    /// First free DAF address.
    pub free_address: i32,
    /// Byte order as `SidereonDafByteOrder`.
    pub byte_order: u32,
    /// Null-terminated DAF binary-format label (e.g. `"LTL-IEEE"` or `"BIG-IEEE"`).
    pub binary_format: [c_char; SIDEREON_PCK_WORD_C_BYTES],
}

/// Descriptor for one binary PCK segment from the DAF summary records.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SidereonPckSegmentDescriptor {
    /// Null-terminated segment name from the paired DAF name record.
    pub name: [c_char; SIDEREON_PCK_NAME_C_BYTES],
    /// Coverage start epoch, TDB seconds past J2000.
    pub start_et: f64,
    /// Coverage stop epoch, TDB seconds past J2000.
    pub stop_et: f64,
    /// NAIF binary PCK frame/class identifier.
    pub frame_id: i32,
    /// NAIF inertial base frame identifier.
    pub base_frame_id: i32,
    /// PCK segment data type (`2`, `3`, or `20`).
    pub data_type: i32,
    /// One-based DAF address of the first segment word.
    pub start_address: i32,
    /// One-based DAF address of the final segment word.
    pub end_address: i32,
}

/// Transformation returned from a binary PCK segment relative to a NAIF
/// built-in inertial base frame (`1..=21`).
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonPckTransform {
    /// NAIF binary PCK frame/class identifier evaluated.
    pub frame_id: i32,
    /// NAIF inertial base frame identifier.
    pub base_frame_id: i32,
    /// Evaluation epoch, TDB seconds past J2000.
    pub et_tdb_s: f64,
    /// 3x3 rotation matrix from `base_frame_id` into `frame_id`.
    pub rotation: [[f64; 3]; 3],
    /// Time derivative `dR/dt` of `rotation` in `s^-1`.
    pub rotation_rate: [[f64; 3]; 3],
    /// Full 6x6 SPICE-layout state transformation matrix `[[R, 0], [dR/dt, R]]`.
    pub state_transform_6x6: [[f64; 6]; 6],
    /// Angular velocity vector (rad/s) of `frame_id` relative to `base_frame_id`,
    /// expressed in `base_frame_id`.
    pub angular_velocity_base_rad_s: [f64; 3],
}

/// Metadata for a [`SidereonMoonFrameSeries`].
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonMoonFrameSeriesInfo {
    /// Lunar series selector (`SidereonMoonFrameSeries`).
    pub series: u32,
    /// NAIF binary PCK frame ID of the Principal-Axis (PA) frame.
    pub pa_frame_id: i32,
    /// NAIF frame ID of the Mean-Earth/Polar-Axis (ME) frame.
    pub me_frame_id: i32,
    /// Euler angles `[z, y, x]` in arcseconds defining `ME -> PA`.
    pub me_to_pa_euler_arcsec: [f64; 3],
    /// Tagged PA frame descriptor.
    pub pa_frame: SidereonBodyFixedFrame,
    /// Tagged ME frame descriptor.
    pub me_frame: SidereonBodyFixedFrame,
}

/// Reference triaxial ellipsoid for a solar-system body, in kilometres.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodyEllipsoid {
    /// Semi-axis along body-fixed `+X` (prime meridian), kilometres.
    pub a_km: f64,
    /// Semi-axis along body-fixed `+Y` (`90°` east of prime meridian), kilometres.
    pub b_km: f64,
    /// Semi-axis along body-fixed `+Z` (north pole of rotation), kilometres.
    pub c_km: f64,
}

/// Planetocentric (latitudinal) coordinates in a body-fixed frame.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonPlanetocentricPosition {
    /// Positive-east longitude in radians.
    pub longitude_east_rad: f64,
    /// Planetocentric latitude in radians on `[-pi/2, pi/2]`.
    pub latitude_rad: f64,
    /// Radial distance from the body center in kilometres (`>= 0`).
    pub radius_km: f64,
}

/// Planetographic coordinates on a spherical, biaxial, or triaxial body.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonPlanetographicPosition {
    /// Planetographic longitude in radians.
    pub longitude_rad: f64,
    /// Planetographic latitude (angle of outward normal from equator) in radians.
    pub latitude_rad: f64,
    /// Signed altitude above the reference ellipsoid along the outward normal, km.
    pub altitude_km: f64,
    /// Positive longitude direction as `SidereonPositiveLongitudeSense`.
    pub longitude_sense: u32,
}

/// Local East-North-Up orthonormal basis at a surface observer site, expressed
/// in the observer's body-fixed frame.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonLocalEnuBasis {
    /// Unit local East vector in the body-fixed frame.
    pub east: [f64; 3],
    /// Unit local North vector in the body-fixed frame.
    pub north: [f64; 3],
    /// Unit local Up (outward ellipsoid normal) vector in the body-fixed frame.
    pub up: [f64; 3],
}

/// Topocentric look angle from a surface observer on a solar-system body.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodySurfaceLookAngle {
    /// Azimuth in degrees clockwise from local north on `[0, 360)`.
    pub azimuth_deg: f64,
    /// Elevation in degrees positive above the local horizon on `[-90, 90]`.
    pub elevation_deg: f64,
    /// Slant range from the observer to the target in kilometres.
    pub range_km: f64,
    /// Azimuth in radians clockwise from local north on `[0, 2*pi)`.
    pub azimuth_rad: f64,
    /// Elevation in radians positive above the local horizon on `[-pi/2, pi/2]`.
    pub elevation_rad: f64,
    /// Observer-to-target vector in local `[east, north, up]` coordinates, km.
    pub topocentric_enu_km: [f64; 3],
}

/// An observer located on or above the surface of a solar-system body, tagged
/// with its body-fixed frame and reference ellipsoid.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodySurfaceObserver {
    /// Body-fixed reference frame of the observer's site coordinates.
    pub frame: SidereonBodyFixedFrame,
    /// Reference ellipsoid used to define local Up (horizon) and North.
    pub ellipsoid: SidereonBodyEllipsoid,
    /// Observer Cartesian `[x, y, z]` position in `frame`, in kilometres.
    pub position_km: [f64; 3],
}

/// Result of a sub-observer point computation on a reference ellipsoid.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonSubPointResult {
    /// Sub-observer point on the ellipsoid surface in the body-fixed frame.
    pub surface_point: SidereonBodyFixedPositionKm,
    /// Vector from the observer to `surface_point` in the body-fixed frame, km.
    pub observer_to_surface_km: [f64; 3],
    /// Distance from the observer to `surface_point`, km.
    pub range_km: f64,
    /// Signed height above the ellipsoid, km (negative inside).
    pub altitude_km: f64,
    /// Outward unit surface normal at `surface_point` in the body-fixed frame.
    pub surface_normal: [f64; 3],
}

/// Surface illumination angles (phase, incidence, emission) at a surface point.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonIlluminationAngles {
    /// Phase angle in radians on `[0, pi]`.
    pub phase_rad: f64,
    /// Incidence (solar zenith) angle in radians on `[0, pi]`.
    pub incidence_rad: f64,
    /// Emission angle in radians on `[0, pi]`.
    pub emission_rad: f64,
    /// Phase angle in degrees on `[0, 180]`.
    pub phase_deg: f64,
    /// Incidence angle in degrees on `[0, 180]`.
    pub incidence_deg: f64,
    /// Emission angle in degrees on `[0, 180]`.
    pub emission_deg: f64,
    /// Illuminator elevation above the local tangent plane (`90 - incidence_deg`).
    pub illuminator_elevation_deg: f64,
}

/// Versioned options controlling light time, solar deflection, and stellar
/// aberration in `sidereon_observe_from_body_surface_*`.
/// Initialize with `sidereon_body_observe_options_v1_default`,
/// `sidereon_body_observe_options_v1_geometric`, or
/// `sidereon_body_observe_options_v1_astrometric`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SidereonBodyObserveOptionsV1 {
    /// Must equal `SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI` (`1`).
    pub abi_version: u32,
    /// Solve iterative retarded-time (light-time) equation for target position.
    pub light_time: bool,
    /// Apply solar gravitational light deflection.
    pub deflection: bool,
    /// Apply special-relativistic Lorentz stellar aberration.
    pub aberration: bool,
}

/// Full result of `sidereon_observe_from_body_surface_*`.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct SidereonBodySurfaceObservation {
    /// Apparent (or geometric/astrometric) look angle and range.
    pub look_angle: SidereonBodySurfaceLookAngle,
    /// One-way light time in seconds (`0.0` when `light_time` is false).
    pub light_time_s: f64,
    /// Retarded (or geometric) observer-to-target vector in ICRF/J2000 before
    /// deflection and aberration, in kilometres.
    pub astrometric_icrf_km: [f64; 3],
    /// Final observer-to-target vector in ICRF/J2000 after deflection and
    /// aberration, in kilometres.
    pub apparent_icrf_km: [f64; 3],
    /// Final observer-to-target vector expressed in `observer.frame`, in km.
    pub apparent_body_fixed_km: [f64; 3],
}

// --- Enum / struct conversion helpers ----------------------------------------

pub(crate) fn daf_file_record_to_c(
    fr: &sidereon_core::astro::spk::DafFileRecord,
) -> SidereonDafFileRecord {
    SidereonDafFileRecord {
        id_word: fixed_c_chars::<SIDEREON_PCK_WORD_C_BYTES>(&fr.id_word),
        file_type: fixed_c_chars::<SIDEREON_PCK_WORD_C_BYTES>(&fr.file_type),
        double_components: fr.double_components,
        integer_components: fr.integer_components,
        internal_name: fixed_c_chars::<SIDEREON_PCK_NAME_C_BYTES>(&fr.internal_name),
        forward_record: fr.forward_record,
        backward_record: fr.backward_record,
        free_address: fr.free_address,
        byte_order: match fr.byte_order {
            DafByteOrder::LittleEndian => SidereonDafByteOrder::LittleEndian as u32,
            DafByteOrder::BigEndian => SidereonDafByteOrder::BigEndian as u32,
        },
        binary_format: fixed_c_chars::<SIDEREON_PCK_WORD_C_BYTES>(&fr.binary_format),
    }
}

fn iau_body_from_c(op: &str, code: u32) -> Result<bf::IauBody, SidereonStatus> {
    bf::IauBody::ALL.get(code as usize).copied().ok_or_else(|| {
        set_last_error(format!("{op}: invalid SidereonIauBody code {code}"));
        SidereonStatus::InvalidArgument
    })
}

fn iau_body_to_c(body: bf::IauBody) -> u32 {
    bf::IauBody::ALL
        .iter()
        .position(|candidate| *candidate == body)
        .expect("all IauBody variants are in IauBody::ALL") as u32
}

fn moon_series_from_c(op: &str, code: u32) -> Result<bf::MoonFrameSeries, SidereonStatus> {
    match code {
        x if x == SidereonMoonFrameSeries::De421 as u32 => Ok(bf::MoonFrameSeries::De421),
        x if x == SidereonMoonFrameSeries::De440 as u32 => Ok(bf::MoonFrameSeries::De440),
        other => {
            set_last_error(format!(
                "{op}: invalid SidereonMoonFrameSeries code {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn moon_series_to_c(series: bf::MoonFrameSeries) -> u32 {
    match series {
        bf::MoonFrameSeries::De421 => SidereonMoonFrameSeries::De421 as u32,
        bf::MoonFrameSeries::De440 => SidereonMoonFrameSeries::De440 as u32,
        _ => SidereonMoonFrameSeries::De440 as u32,
    }
}

fn longitude_sense_from_c(
    op: &str,
    code: u32,
) -> Result<bf::PositiveLongitudeSense, SidereonStatus> {
    match code {
        x if x == SidereonPositiveLongitudeSense::East as u32 => {
            Ok(bf::PositiveLongitudeSense::East)
        }
        x if x == SidereonPositiveLongitudeSense::West as u32 => {
            Ok(bf::PositiveLongitudeSense::West)
        }
        other => {
            set_last_error(format!(
                "{op}: invalid SidereonPositiveLongitudeSense code {other}"
            ));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn longitude_sense_to_c(sense: bf::PositiveLongitudeSense) -> u32 {
    match sense {
        bf::PositiveLongitudeSense::East => SidereonPositiveLongitudeSense::East as u32,
        bf::PositiveLongitudeSense::West => SidereonPositiveLongitudeSense::West as u32,
        _ => SidereonPositiveLongitudeSense::East as u32,
    }
}

fn sub_point_method_from_c(op: &str, code: u32) -> Result<bf::SubPointMethod, SidereonStatus> {
    match code {
        x if x == SidereonSubPointMethod::NearPoint as u32 => Ok(bf::SubPointMethod::NearPoint),
        x if x == SidereonSubPointMethod::Intercept as u32 => Ok(bf::SubPointMethod::Intercept),
        other => {
            set_last_error(format!("{op}: invalid SidereonSubPointMethod code {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn body_fixed_frame_to_c(frame: bf::BodyFixedFrame) -> SidereonBodyFixedFrame {
    match frame {
        bf::BodyFixedFrame::Iau(body) => SidereonBodyFixedFrame {
            kind: SidereonBodyFixedFrameKind::Iau as u32,
            iau_body: iau_body_to_c(body),
            moon_series: 0,
            pck_frame_id: 0,
            body_id: body.naif_id(),
        },
        bf::BodyFixedFrame::MoonPa(series) => SidereonBodyFixedFrame {
            kind: SidereonBodyFixedFrameKind::MoonPa as u32,
            iau_body: 0,
            moon_series: moon_series_to_c(series),
            pck_frame_id: series.pa_frame_id(),
            body_id: bf::NAIF_MOON_ID,
        },
        bf::BodyFixedFrame::MoonMe(series) => SidereonBodyFixedFrame {
            kind: SidereonBodyFixedFrameKind::MoonMe as u32,
            iau_body: 0,
            moon_series: moon_series_to_c(series),
            pck_frame_id: series.me_frame_id(),
            body_id: bf::NAIF_MOON_ID,
        },
        bf::BodyFixedFrame::PckFrame { frame_id, body_id } => SidereonBodyFixedFrame {
            kind: SidereonBodyFixedFrameKind::PckFrame as u32,
            iau_body: 0,
            moon_series: 0,
            pck_frame_id: frame_id,
            body_id,
        },
        _ => SidereonBodyFixedFrame::default(),
    }
}

fn body_fixed_frame_from_c(
    op: &str,
    frame: &SidereonBodyFixedFrame,
) -> Result<bf::BodyFixedFrame, SidereonStatus> {
    match frame.kind {
        x if x == SidereonBodyFixedFrameKind::Iau as u32 => {
            let body = iau_body_from_c(op, frame.iau_body)?;
            if frame.moon_series != 0 {
                set_last_error(format!(
                    "{op}: non-zero moon_series {} on IAU body-fixed frame",
                    frame.moon_series
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            if frame.pck_frame_id != 0 {
                set_last_error(format!(
                    "{op}: non-zero pck_frame_id {} on IAU body-fixed frame",
                    frame.pck_frame_id
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            if frame.body_id != 0 && frame.body_id != body.naif_id() {
                set_last_error(format!(
                    "{op}: body_id {} does not match IAU body {} (NAIF {})",
                    frame.body_id,
                    body.name(),
                    body.naif_id()
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            Ok(bf::BodyFixedFrame::Iau(body))
        }
        x if x == SidereonBodyFixedFrameKind::MoonPa as u32 => {
            let series = moon_series_from_c(op, frame.moon_series)?;
            if frame.iau_body != 0 {
                set_last_error(format!(
                    "{op}: non-zero iau_body {} on MoonPa body-fixed frame",
                    frame.iau_body
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            if frame.pck_frame_id != 0 && frame.pck_frame_id != series.pa_frame_id() {
                set_last_error(format!(
                    "{op}: pck_frame_id {} does not match MoonPa series frame {}",
                    frame.pck_frame_id,
                    series.pa_frame_id()
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            if frame.body_id != 0 && frame.body_id != bf::NAIF_MOON_ID {
                set_last_error(format!(
                    "{op}: body_id {} does not match Moon NAIF id {}",
                    frame.body_id,
                    bf::NAIF_MOON_ID
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            Ok(bf::BodyFixedFrame::MoonPa(series))
        }
        x if x == SidereonBodyFixedFrameKind::MoonMe as u32 => {
            let series = moon_series_from_c(op, frame.moon_series)?;
            if frame.iau_body != 0 {
                set_last_error(format!(
                    "{op}: non-zero iau_body {} on MoonMe body-fixed frame",
                    frame.iau_body
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            if frame.pck_frame_id != 0 && frame.pck_frame_id != series.me_frame_id() {
                set_last_error(format!(
                    "{op}: pck_frame_id {} does not match MoonMe series frame {}",
                    frame.pck_frame_id,
                    series.me_frame_id()
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            if frame.body_id != 0 && frame.body_id != bf::NAIF_MOON_ID {
                set_last_error(format!(
                    "{op}: body_id {} does not match Moon NAIF id {}",
                    frame.body_id,
                    bf::NAIF_MOON_ID
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            Ok(bf::BodyFixedFrame::MoonMe(series))
        }
        x if x == SidereonBodyFixedFrameKind::PckFrame as u32 => {
            if frame.iau_body != 0 {
                set_last_error(format!(
                    "{op}: non-zero iau_body {} on PckFrame body-fixed frame",
                    frame.iau_body
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            if frame.moon_series != 0 {
                set_last_error(format!(
                    "{op}: non-zero moon_series {} on PckFrame body-fixed frame",
                    frame.moon_series
                ));
                return Err(SidereonStatus::InvalidArgument);
            }
            Ok(bf::BodyFixedFrame::PckFrame {
                frame_id: frame.pck_frame_id,
                body_id: frame.body_id,
            })
        }
        other => {
            set_last_error(format!("{op}: invalid SidereonBodyFixedFrameKind {other}"));
            Err(SidereonStatus::InvalidArgument)
        }
    }
}

fn body_fixed_position_to_c(pos: bf::BodyFixedPositionKm) -> SidereonBodyFixedPositionKm {
    SidereonBodyFixedPositionKm {
        frame: body_fixed_frame_to_c(pos.frame),
        position_km: pos.position_km,
    }
}

fn body_fixed_position_from_c(
    op: &str,
    pos: &SidereonBodyFixedPositionKm,
) -> Result<bf::BodyFixedPositionKm, SidereonStatus> {
    let frame = body_fixed_frame_from_c(op, &pos.frame)?;
    bf::BodyFixedPositionKm::new(frame, pos.position_km)
        .map_err(|err| map_body_frame_error(op, err))
}

fn body_fixed_state_to_c(state: bf::BodyFixedStateKm) -> SidereonBodyFixedStateKm {
    SidereonBodyFixedStateKm {
        frame: body_fixed_frame_to_c(state.frame),
        position_km: state.position_km,
        velocity_km_s: state.velocity_km_s,
    }
}

fn body_fixed_state_from_c(
    op: &str,
    state: &SidereonBodyFixedStateKm,
) -> Result<bf::BodyFixedStateKm, SidereonStatus> {
    let frame = body_fixed_frame_from_c(op, &state.frame)?;
    bf::BodyFixedStateKm::new(frame, state.position_km, state.velocity_km_s)
        .map_err(|err| map_body_frame_error(op, err))
}

fn body_inertial_position_to_c(pos: bf::BodyInertialPositionKm) -> SidereonBodyInertialPositionKm {
    SidereonBodyInertialPositionKm {
        center_body_id: pos.center_body_id,
        position_km: pos.position_km,
    }
}

fn body_inertial_position_from_c(
    op: &str,
    pos: &SidereonBodyInertialPositionKm,
) -> Result<bf::BodyInertialPositionKm, SidereonStatus> {
    bf::BodyInertialPositionKm::new(pos.center_body_id, pos.position_km)
        .map_err(|err| map_body_frame_error(op, err))
}

fn body_inertial_state_to_c(state: bf::BodyInertialStateKm) -> SidereonBodyInertialStateKm {
    SidereonBodyInertialStateKm {
        center_body_id: state.center_body_id,
        position_km: state.position_km,
        velocity_km_s: state.velocity_km_s,
    }
}

fn body_inertial_state_from_c(
    op: &str,
    state: &SidereonBodyInertialStateKm,
) -> Result<bf::BodyInertialStateKm, SidereonStatus> {
    bf::BodyInertialStateKm::new(state.center_body_id, state.position_km, state.velocity_km_s)
        .map_err(|err| map_body_frame_error(op, err))
}

fn body_ellipsoid_to_c(ell: bf::BodyEllipsoid) -> SidereonBodyEllipsoid {
    SidereonBodyEllipsoid {
        a_km: ell.a_km,
        b_km: ell.b_km,
        c_km: ell.c_km,
    }
}

fn body_ellipsoid_from_c(
    op: &str,
    ell: &SidereonBodyEllipsoid,
) -> Result<bf::BodyEllipsoid, SidereonStatus> {
    bf::BodyEllipsoid::triaxial(ell.a_km, ell.b_km, ell.c_km)
        .map_err(|err| map_body_frame_error(op, err))
}

fn planetocentric_to_c(pos: bf::PlanetocentricPosition) -> SidereonPlanetocentricPosition {
    SidereonPlanetocentricPosition {
        longitude_east_rad: pos.longitude_east_rad,
        latitude_rad: pos.latitude_rad,
        radius_km: pos.radius_km,
    }
}

fn planetocentric_from_c(
    op: &str,
    pos: &SidereonPlanetocentricPosition,
) -> Result<bf::PlanetocentricPosition, SidereonStatus> {
    bf::PlanetocentricPosition::from_radians(
        pos.longitude_east_rad,
        pos.latitude_rad,
        pos.radius_km,
    )
    .map_err(|err| map_body_frame_error(op, err))
}

fn planetographic_to_c(pos: bf::PlanetographicPosition) -> SidereonPlanetographicPosition {
    SidereonPlanetographicPosition {
        longitude_rad: pos.longitude_rad,
        latitude_rad: pos.latitude_rad,
        altitude_km: pos.altitude_km,
        longitude_sense: longitude_sense_to_c(pos.longitude_sense),
    }
}

fn planetographic_from_c(
    op: &str,
    pos: &SidereonPlanetographicPosition,
) -> Result<bf::PlanetographicPosition, SidereonStatus> {
    let sense = longitude_sense_from_c(op, pos.longitude_sense)?;
    bf::PlanetographicPosition::from_radians(
        pos.longitude_rad,
        pos.latitude_rad,
        pos.altitude_km,
        sense,
    )
    .map_err(|err| map_body_frame_error(op, err))
}

fn surface_observer_to_c(obs: bf::BodySurfaceObserver) -> SidereonBodySurfaceObserver {
    SidereonBodySurfaceObserver {
        frame: body_fixed_frame_to_c(obs.frame),
        ellipsoid: body_ellipsoid_to_c(obs.ellipsoid),
        position_km: obs.position_km,
    }
}

fn surface_observer_from_c(
    op: &str,
    obs: &SidereonBodySurfaceObserver,
    as_body_observe_error: bool,
) -> Result<bf::BodySurfaceObserver, SidereonStatus> {
    let frame = body_fixed_frame_from_c(op, &obs.frame)?;
    let map_err = |err: bf::BodyFrameError| {
        if as_body_observe_error {
            map_body_observe_error(op, bf::BodyObserveError::BodyFrame(err))
        } else {
            map_body_frame_error(op, err)
        }
    };
    let ellipsoid =
        bf::BodyEllipsoid::triaxial(obs.ellipsoid.a_km, obs.ellipsoid.b_km, obs.ellipsoid.c_km)
            .map_err(map_err)?;
    let position = bf::BodyFixedPositionKm::new(frame, obs.position_km).map_err(map_err)?;
    bf::BodySurfaceObserver::from_body_fixed(position, ellipsoid).map_err(map_err)
}

fn look_angle_to_c(la: bf::BodySurfaceLookAngle) -> SidereonBodySurfaceLookAngle {
    SidereonBodySurfaceLookAngle {
        azimuth_deg: la.azimuth_deg,
        elevation_deg: la.elevation_deg,
        range_km: la.range_km,
        azimuth_rad: la.azimuth_rad,
        elevation_rad: la.elevation_rad,
        topocentric_enu_km: la.topocentric_enu_km,
    }
}

fn observation_to_c(obs: bf::BodySurfaceObservation) -> SidereonBodySurfaceObservation {
    SidereonBodySurfaceObservation {
        look_angle: look_angle_to_c(obs.look_angle),
        light_time_s: obs.light_time_s,
        astrometric_icrf_km: obs.astrometric_icrf_km,
        apparent_icrf_km: obs.apparent_icrf_km,
        apparent_body_fixed_km: obs.apparent_body_fixed_km,
    }
}

fn pck_transform_to_c(tf: bf::PckTransform) -> SidereonPckTransform {
    SidereonPckTransform {
        frame_id: tf.frame_id,
        base_frame_id: tf.base_frame_id,
        et_tdb_s: tf.et_tdb_s,
        rotation: tf.rotation,
        rotation_rate: tf.rotation_rate,
        state_transform_6x6: tf.state_transform_6x6(),
        angular_velocity_base_rad_s: tf.angular_velocity_base_rad_s(),
    }
}

fn observe_options_from_c(
    op: &str,
    options: *const SidereonBodyObserveOptionsV1,
) -> Result<bf::BodyObserveOptions, SidereonStatus> {
    if options.is_null() {
        return Ok(bf::BodyObserveOptions::default());
    }
    let opts = unsafe { &*options };
    if opts.abi_version != SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI {
        set_last_error(format!(
            "{op}: unsupported SidereonBodyObserveOptionsV1 abi_version {}",
            opts.abi_version
        ));
        return Err(SidereonStatus::InvalidArgument);
    }
    Ok(bf::BodyObserveOptions::default()
        .with_light_time(opts.light_time)
        .with_deflection(opts.deflection)
        .with_aberration(opts.aberration))
}

// --- Engine error serialization ----------------------------------------------

fn error_node(kind: &str, fields: Value) -> Value {
    json!({
        "kind": kind,
        "fields": fields,
    })
}

fn body_fixed_frame_json(frame: bf::BodyFixedFrame) -> Value {
    match frame {
        bf::BodyFixedFrame::Iau(body) => json!({
            "kind": "iau",
            "body": body.name(),
            "iau_frame_name": body.iau_frame_name(),
            "naif_id": body.naif_id(),
        }),
        bf::BodyFixedFrame::MoonPa(series) => json!({
            "kind": "moon_pa",
            "series": match series {
                bf::MoonFrameSeries::De421 => "de421",
                bf::MoonFrameSeries::De440 => "de440",
                _ => "unknown",
            },
            "frame_id": series.pa_frame_id(),
            "body_id": bf::NAIF_MOON_ID,
        }),
        bf::BodyFixedFrame::MoonMe(series) => json!({
            "kind": "moon_me",
            "series": match series {
                bf::MoonFrameSeries::De421 => "de421",
                bf::MoonFrameSeries::De440 => "de440",
                _ => "unknown",
            },
            "frame_id": series.me_frame_id(),
            "body_id": bf::NAIF_MOON_ID,
        }),
        bf::BodyFixedFrame::PckFrame { frame_id, body_id } => json!({
            "kind": "pck_frame",
            "frame_id": frame_id,
            "body_id": body_id,
        }),
        other => json!({
            "kind": "unknown",
            "debug": format!("{other:?}"),
        }),
    }
}

pub(crate) fn body_frame_error_value(error: &bf::BodyFrameError) -> Value {
    use bf::BodyFrameError as E;
    match error {
        E::InvalidInput { field, reason } => error_node(
            "invalid_input",
            json!({
                "field": field,
                "reason": reason,
            }),
        ),
        E::UnknownBody { naif_id } => error_node(
            "unknown_body",
            json!({
                "naif_id": naif_id,
            }),
        ),
        E::FrameMismatch { expected, actual } => error_node(
            "frame_mismatch",
            json!({
                "expected": body_fixed_frame_json(*expected),
                "actual": body_fixed_frame_json(*actual),
            }),
        ),
        E::CenterMismatch { expected, actual } => error_node(
            "center_mismatch",
            json!({
                "expected": expected,
                "actual": actual,
            }),
        ),
        E::DegenerateGeometry { reason } => error_node(
            "degenerate_geometry",
            json!({
                "reason": reason,
            }),
        ),
        E::NonFinite => error_node("non_finite", json!({})),
        other => error_node("unknown", json!({ "message": other.to_string() })),
    }
}

fn body_frame_error_status(err: &bf::BodyFrameError) -> SidereonStatus {
    use bf::BodyFrameError as E;
    match err {
        E::InvalidInput { .. }
        | E::UnknownBody { .. }
        | E::FrameMismatch { .. }
        | E::CenterMismatch { .. }
        | E::DegenerateGeometry { .. } => SidereonStatus::InvalidArgument,
        E::NonFinite => SidereonStatus::Solve,
        _ => SidereonStatus::Solve,
    }
}

fn map_body_frame_error(fn_name: &str, err: bf::BodyFrameError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::BodyFrame,
        fn_name,
        body_frame_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    body_frame_error_status(&err)
}

pub(crate) fn pck_error_value(error: &bf::PckError) -> Value {
    use bf::PckError as E;
    match error {
        E::Io { path, message } => error_node("io", json!({ "path": path, "message": message })),
        E::Truncated {
            context,
            needed,
            actual,
        } => error_node(
            "truncated",
            json!({ "context": context, "needed": needed, "actual": actual }),
        ),
        E::UnsupportedDafId { id_word } => {
            error_node("unsupported_daf_id", json!({ "id_word": id_word }))
        }
        E::UnsupportedBinaryFormat { binary_format } => error_node(
            "unsupported_binary_format",
            json!({ "binary_format": binary_format }),
        ),
        E::UnsupportedSummaryShape { nd, ni } => {
            error_node("unsupported_summary_shape", json!({ "nd": nd, "ni": ni }))
        }
        E::InvalidField { field, value } => {
            error_node("invalid_field", json!({ "field": field, "value": value }))
        }
        E::InvalidDoubleField { field, value } => error_node(
            "invalid_double_field",
            json!({ "field": field, "value": engine_f64(*value) }),
        ),
        E::UnknownFrame { frame_id } => {
            error_node("unknown_frame", json!({ "frame_id": frame_id }))
        }
        E::OutOfCoverage {
            et,
            start_et,
            stop_et,
        } => error_node(
            "out_of_coverage",
            json!({
                "et": engine_f64(*et),
                "start_et": engine_f64(*start_et),
                "stop_et": engine_f64(*stop_et),
            }),
        ),
        E::CoverageGap { frame_id, et } => error_node(
            "coverage_gap",
            json!({ "frame_id": frame_id, "et": engine_f64(*et) }),
        ),
        E::UnsupportedSegmentType { data_type } => error_node(
            "unsupported_segment_type",
            json!({ "data_type": data_type }),
        ),
        E::InvalidSegmentLayout { context } => {
            error_node("invalid_segment_layout", json!({ "context": context }))
        }
        E::NonInertialFrameRotation { from, to } => error_node(
            "non_inertial_frame_rotation",
            json!({ "from": from, "to": to }),
        ),
        E::NonFinite => error_node("non_finite", json!({})),
        other => error_node("unknown", json!({ "message": other.to_string() })),
    }
}

fn map_pck_error(fn_name: &str, err: bf::PckError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::Pck,
        fn_name,
        pck_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    use bf::PckError as E;
    match err {
        E::Io { .. }
        | E::Truncated { .. }
        | E::UnsupportedDafId { .. }
        | E::UnsupportedBinaryFormat { .. }
        | E::UnsupportedSummaryShape { .. }
        | E::InvalidField { .. }
        | E::InvalidDoubleField { .. }
        | E::UnknownFrame { .. }
        | E::InvalidSegmentLayout { .. } => SidereonStatus::InvalidArgument,
        E::OutOfCoverage { .. }
        | E::CoverageGap { .. }
        | E::UnsupportedSegmentType { .. }
        | E::NonInertialFrameRotation { .. }
        | E::NonFinite => SidereonStatus::Solve,
        _ => SidereonStatus::Solve,
    }
}

pub(crate) fn body_observe_error_value(error: &bf::BodyObserveError) -> Value {
    use bf::BodyObserveError as E;
    match error {
        E::BodyFrame(inner) => error_node(
            "body_frame",
            json!({ "cause": body_frame_error_value(inner) }),
        ),
        E::Spk(inner) => error_node("spk", json!({ "cause": spk_error_value(inner) })),
        E::ObserverSpeedExceedsLimit {
            speed_km_s,
            limit_km_s,
        } => error_node(
            "observer_speed_exceeds_limit",
            json!({
                "speed_km_s": engine_f64(*speed_km_s),
                "limit_km_s": engine_f64(*limit_km_s),
            }),
        ),
        E::NonFinite => error_node("non_finite", json!({})),
        E::DegenerateGeometry => error_node("degenerate_geometry", json!({})),
        other => error_node("unknown", json!({ "message": other.to_string() })),
    }
}

fn map_body_observe_error(fn_name: &str, err: bf::BodyObserveError) -> SidereonStatus {
    record_engine_error(
        SidereonEngineErrorFamily::BodyObserve,
        fn_name,
        body_observe_error_value(&err),
    );
    set_last_error(format!("{fn_name}: {err}"));
    use bf::BodyObserveError as E;
    match &err {
        E::BodyFrame(inner) => body_frame_error_status(inner),
        E::Spk(inner) => spk_error_status(inner),
        E::ObserverSpeedExceedsLimit { .. } => SidereonStatus::InvalidArgument,
        E::NonFinite | E::DegenerateGeometry => SidereonStatus::Solve,
        _ => SidereonStatus::Solve,
    }
}

// --- Frame and tagged position/state constructors ----------------------------

/// Build an IAU body-fixed frame tag for `iau_body` (`SidereonIauBody`).
///
/// Safety: `out_frame` must point to writable `SidereonBodyFixedFrame` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_frame_iau(
    iau_body: u32,
    out_frame: *mut SidereonBodyFixedFrame,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_frame_iau";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_frame = c_try!(require_out(out_frame, OP, "out_frame"));
        *out_frame = SidereonBodyFixedFrame::default();
        let body = c_try!(iau_body_from_c(OP, iau_body));
        *out_frame = body_fixed_frame_to_c(body.frame());
        SidereonStatus::Ok
    })
}

/// Build a lunar Principal-Axis (`MoonPa`) frame tag for `series`
/// (`SidereonMoonFrameSeries`).
///
/// Safety: `out_frame` must point to writable `SidereonBodyFixedFrame` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_frame_moon_pa(
    series: u32,
    out_frame: *mut SidereonBodyFixedFrame,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_frame_moon_pa";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_frame = c_try!(require_out(out_frame, OP, "out_frame"));
        *out_frame = SidereonBodyFixedFrame::default();
        let series = c_try!(moon_series_from_c(OP, series));
        *out_frame = body_fixed_frame_to_c(series.pa_frame());
        SidereonStatus::Ok
    })
}

/// Build a lunar Mean-Earth/Polar-Axis (`MoonMe`) frame tag for `series`
/// (`SidereonMoonFrameSeries`).
///
/// Safety: `out_frame` must point to writable `SidereonBodyFixedFrame` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_frame_moon_me(
    series: u32,
    out_frame: *mut SidereonBodyFixedFrame,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_frame_moon_me";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_frame = c_try!(require_out(out_frame, OP, "out_frame"));
        *out_frame = SidereonBodyFixedFrame::default();
        let series = c_try!(moon_series_from_c(OP, series));
        *out_frame = body_fixed_frame_to_c(series.me_frame());
        SidereonStatus::Ok
    })
}

/// Build a NAIF binary PCK body-fixed frame tag for `(frame_id, body_id)`.
///
/// Safety: `out_frame` must point to writable `SidereonBodyFixedFrame` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_frame_pck(
    frame_id: i32,
    body_id: i32,
    out_frame: *mut SidereonBodyFixedFrame,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_frame_pck";
    clear_outputs!([out_frame], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_frame = c_try!(require_out(out_frame, OP, "out_frame"));
        *out_frame = body_fixed_frame_to_c(bf::BodyFixedFrame::PckFrame { frame_id, body_id });
        SidereonStatus::Ok
    })
}

/// Query the NAIF center body ID of a `SidereonBodyFixedFrame`.
///
/// Safety: `frame` must point to a readable `SidereonBodyFixedFrame`;
/// `out_body_id` must point to writable `int32_t` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_frame_center_body_id(
    frame: *const SidereonBodyFixedFrame,
    out_body_id: *mut i32,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_frame_center_body_id";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_body_id = c_try!(require_out(out_body_id, OP, "out_body_id"));
        *out_body_id = 0;
        let frame = c_try!(require_ref(frame, OP, "frame"));
        let core_frame = c_try!(body_fixed_frame_from_c(OP, frame));
        *out_body_id = core_frame.center_body_id();
        SidereonStatus::Ok
    })
}

/// Construct a validated body-fixed Cartesian position in kilometres.
///
/// Safety: `frame` points to a readable `SidereonBodyFixedFrame`; `position_km`
/// points to 3 readable doubles; `out_position` points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_position_km_new(
    frame: *const SidereonBodyFixedFrame,
    position_km: *const f64,
    out_position: *mut SidereonBodyFixedPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_position_km_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        *out_position = SidereonBodyFixedPositionKm::default();
        let frame = c_try!(require_ref(frame, OP, "frame"));
        let core_frame = c_try!(body_fixed_frame_from_c(OP, frame));
        let pos = c_try!(read_vec3(OP, "position_km", position_km));
        match bf::BodyFixedPositionKm::new(core_frame, pos) {
            Ok(val) => {
                *out_position = body_fixed_position_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct a validated body-fixed Cartesian state in km and km/s.
///
/// Safety: `frame` points to a readable `SidereonBodyFixedFrame`; `position_km`
/// and `velocity_km_s` each point to 3 readable doubles; `out_state` points to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_state_km_new(
    frame: *const SidereonBodyFixedFrame,
    position_km: *const f64,
    velocity_km_s: *const f64,
    out_state: *mut SidereonBodyFixedStateKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_state_km_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_state = c_try!(require_out(out_state, OP, "out_state"));
        *out_state = SidereonBodyFixedStateKm::default();
        let frame = c_try!(require_ref(frame, OP, "frame"));
        let core_frame = c_try!(body_fixed_frame_from_c(OP, frame));
        let pos = c_try!(read_vec3(OP, "position_km", position_km));
        let vel = c_try!(read_vec3(OP, "velocity_km_s", velocity_km_s));
        match bf::BodyFixedStateKm::new(core_frame, pos, vel) {
            Ok(val) => {
                *out_state = body_fixed_state_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct a validated body-centered ICRF/J2000 position in kilometres.
///
/// Safety: `position_km` points to 3 readable doubles; `out_position` points to
/// writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_inertial_position_km_new(
    center_body_id: i32,
    position_km: *const f64,
    out_position: *mut SidereonBodyInertialPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_inertial_position_km_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        *out_position = SidereonBodyInertialPositionKm::default();
        let pos = c_try!(read_vec3(OP, "position_km", position_km));
        match bf::BodyInertialPositionKm::new(center_body_id, pos) {
            Ok(val) => {
                *out_position = body_inertial_position_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct a validated body-centered ICRF/J2000 state in km and km/s.
///
/// Safety: `position_km` and `velocity_km_s` each point to 3 readable doubles;
/// `out_state` points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_inertial_state_km_new(
    center_body_id: i32,
    position_km: *const f64,
    velocity_km_s: *const f64,
    out_state: *mut SidereonBodyInertialStateKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_inertial_state_km_new";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_state = c_try!(require_out(out_state, OP, "out_state"));
        *out_state = SidereonBodyInertialStateKm::default();
        let pos = c_try!(read_vec3(OP, "position_km", position_km));
        let vel = c_try!(read_vec3(OP, "velocity_km_s", velocity_km_s));
        match bf::BodyInertialStateKm::new(center_body_id, pos, vel) {
            Ok(val) => {
                *out_state = body_inertial_state_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

// --- BodyOrientation handle methods ------------------------------------------

/// Release a `SidereonBodyOrientation` handle. Passing NULL is a no-op.
///
/// Safety: `orientation` must be NULL or a live handle that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_free(orientation: *mut SidereonBodyOrientation) {
    ffi_boundary("sidereon_body_orientation_free", (), || {
        free_boxed(orientation);
    });
}

/// Copy the frame tag, TDB epoch, rotation matrix, and rotation-rate matrix of
/// a `SidereonBodyOrientation` handle.
///
/// Safety: `orientation` is a live handle; `out_info` points to writable
/// `SidereonBodyOrientationInfo` storage disjoint from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_info(
    orientation: *const SidereonBodyOrientation,
    out_info: *mut SidereonBodyOrientationInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_orientation_info";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_info = c_try!(require_out(out_info, OP, "out_info"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_info,
            "out_info",
            orientation,
            "orientation"
        ));
        *out_info = SidereonBodyOrientationInfo::default();
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        *out_info = SidereonBodyOrientationInfo {
            frame: body_fixed_frame_to_c(orientation.inner.frame),
            et_tdb_s: orientation.inner.et_tdb_s,
            rotation_icrf_to_fixed: orientation.inner.rotation_icrf_to_fixed,
            rotation_rate_icrf_to_fixed: orientation.inner.rotation_rate_icrf_to_fixed,
        };
        SidereonStatus::Ok
    })
}

/// Copy the 6x6 SPICE-layout state transformation matrix `[[R, 0], [dR/dt, R]]`
/// in row-major order into `out_matrix` (36 doubles).
///
/// Safety: `orientation` is a live handle; `out_matrix` points to 36 writable
/// doubles disjoint from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_state_transform_6x6(
    orientation: *const SidereonBodyOrientation,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_orientation_state_transform_6x6";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arr = c_try!(require_out_f64_array::<36>(out_matrix, OP, "out_matrix"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_arr,
            "out_matrix",
            orientation,
            "orientation"
        ));
        *out_arr = [0.0; 36];
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let mat = orientation.inner.state_transform_6x6();
        let mut flat = [0.0f64; 36];
        for (i, row) in mat.iter().enumerate() {
            for (j, &val) in row.iter().enumerate() {
                flat[i * 6 + j] = val;
            }
        }
        *out_arr = flat;
        SidereonStatus::Ok
    })
}

/// Compute the angular velocity vector (rad/s) of `orientation`'s frame
/// relative to ICRF/J2000, expressed in ICRF/J2000, matching CSPICE `XF2RAV`.
///
/// Safety: `orientation` is a live handle; `out_rad_s` points to 3 writable
/// doubles disjoint from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_angular_velocity_icrf_rad_s(
    orientation: *const SidereonBodyOrientation,
    out_rad_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_orientation_angular_velocity_icrf_rad_s";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arr = c_try!(require_out_f64_array::<3>(out_rad_s, OP, "out_rad_s"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_arr,
            "out_rad_s",
            orientation,
            "orientation"
        ));
        *out_arr = [0.0; 3];
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        *out_arr = orientation.inner.angular_velocity_icrf_rad_s();
        SidereonStatus::Ok
    })
}

/// Compute the angular velocity vector (rad/s) of `orientation`'s frame
/// relative to ICRF/J2000, expressed in the body-fixed frame.
///
/// Safety: `orientation` is a live handle; `out_rad_s` points to 3 writable
/// doubles disjoint from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_angular_velocity_fixed_rad_s(
    orientation: *const SidereonBodyOrientation,
    out_rad_s: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_orientation_angular_velocity_fixed_rad_s";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arr = c_try!(require_out_f64_array::<3>(out_rad_s, OP, "out_rad_s"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_arr,
            "out_rad_s",
            orientation,
            "orientation"
        ));
        *out_arr = [0.0; 3];
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        *out_arr = orientation.inner.angular_velocity_fixed_rad_s();
        SidereonStatus::Ok
    })
}

/// Transform a body-centered ICRF/J2000 position into `orientation`'s
/// body-fixed frame. Returns a typed `center_mismatch` error if
/// `position->center_body_id` does not match `orientation`'s center body.
///
/// Safety: `orientation` is a live handle; `position` points to a readable
/// `SidereonBodyInertialPositionKm`; `out_position` points to writable storage
/// disjoint from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_icrf_to_body_fixed_position(
    orientation: *const SidereonBodyOrientation,
    position: *const SidereonBodyInertialPositionKm,
    out_position: *mut SidereonBodyFixedPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_orientation_icrf_to_body_fixed_position";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_position,
            "out_position",
            orientation,
            "orientation"
        ));
        *out_position = SidereonBodyFixedPositionKm::default();
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let position = c_try!(require_ref(position, OP, "position"));
        let core_pos = c_try!(body_inertial_position_from_c(OP, position));
        match orientation.inner.icrf_to_body_fixed_position(core_pos) {
            Ok(val) => {
                *out_position = body_fixed_position_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Transform a body-fixed position in `orientation`'s frame into body-centered
/// ICRF/J2000. Returns a typed `frame_mismatch` error if `position->frame`
/// differs from `orientation`'s frame.
///
/// Safety: `orientation` is a live handle; `position` points to a readable
/// `SidereonBodyFixedPositionKm`; `out_position` points to writable storage
/// disjoint from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_body_fixed_to_icrf_position(
    orientation: *const SidereonBodyOrientation,
    position: *const SidereonBodyFixedPositionKm,
    out_position: *mut SidereonBodyInertialPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_orientation_body_fixed_to_icrf_position";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_position,
            "out_position",
            orientation,
            "orientation"
        ));
        *out_position = SidereonBodyInertialPositionKm::default();
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let position = c_try!(require_ref(position, OP, "position"));
        let core_pos = c_try!(body_fixed_position_from_c(OP, position));
        match orientation.inner.body_fixed_to_icrf_position(core_pos) {
            Ok(val) => {
                *out_position = body_inertial_position_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Transform a body-centered ICRF/J2000 state into `orientation`'s body-fixed
/// frame.
///
/// Safety: `orientation` is a live handle; `state` points to a readable
/// `SidereonBodyInertialStateKm`; `out_state` points to writable storage
/// disjoint from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_icrf_to_body_fixed_state(
    orientation: *const SidereonBodyOrientation,
    state: *const SidereonBodyInertialStateKm,
    out_state: *mut SidereonBodyFixedStateKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_orientation_icrf_to_body_fixed_state";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_state = c_try!(require_out(out_state, OP, "out_state"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_state,
            "out_state",
            orientation,
            "orientation"
        ));
        *out_state = SidereonBodyFixedStateKm::default();
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let state = c_try!(require_ref(state, OP, "state"));
        let core_state = c_try!(body_inertial_state_from_c(OP, state));
        match orientation.inner.icrf_to_body_fixed_state(core_state) {
            Ok(val) => {
                *out_state = body_fixed_state_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Transform a body-fixed state in `orientation`'s frame into body-centered
/// ICRF/J2000.
///
/// Safety: `orientation` is a live handle; `state` points to a readable
/// `SidereonBodyFixedStateKm`; `out_state` points to writable storage disjoint
/// from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_orientation_body_fixed_to_icrf_state(
    orientation: *const SidereonBodyOrientation,
    state: *const SidereonBodyFixedStateKm,
    out_state: *mut SidereonBodyInertialStateKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_orientation_body_fixed_to_icrf_state";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_state = c_try!(require_out(out_state, OP, "out_state"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_state,
            "out_state",
            orientation,
            "orientation"
        ));
        *out_state = SidereonBodyInertialStateKm::default();
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let state = c_try!(require_ref(state, OP, "state"));
        let core_state = c_try!(body_fixed_state_from_c(OP, state));
        match orientation.inner.body_fixed_to_icrf_state(core_state) {
            Ok(val) => {
                *out_state = body_inertial_state_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

// --- IAU WGCCRE 2015 models --------------------------------------------------

/// Copy all 61 `SidereonIauBody` enum codes in ascending NAIF ID order using
/// the variable-length output contract.
///
/// Safety: `out_bodies` points to `len` writable `uint32_t` slots or is NULL
/// when `len == 0`; count pointers point to disjoint writable `size_t` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau_body_all(
    out_bodies: *mut u32,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau_body_all";
    clear_outputs!([out_written, out_required; out_bodies => len], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let values: Vec<u32> = bf::IauBody::ALL.iter().map(|b| iau_body_to_c(*b)).collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out_bodies",
            &values,
            out_bodies,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Look up a `SidereonIauBody` code by its NAIF integer body identifier.
/// Returns a typed `unknown_body` error in `SIDEREON_ENGINE_ERROR_FAMILY_BODY_FRAME`
/// when `naif_id` has no built-in IAU model.
///
/// Safety: `out_body` points to writable `uint32_t` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau_body_from_naif_id(
    naif_id: i32,
    out_body: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau_body_from_naif_id";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_body = c_try!(require_out(out_body, OP, "out_body"));
        *out_body = 0;
        match bf::IauBody::from_naif_id(naif_id) {
            Some(body) => {
                *out_body = iau_body_to_c(body);
                SidereonStatus::Ok
            }
            None => map_body_frame_error(OP, bf::BodyFrameError::UnknownBody { naif_id }),
        }
    })
}

/// Copy static metadata (NAIF ID, name, SPICE frame name, reference radii,
/// retrograde flag, positive-longitude sense, and tagged frame) for an IAU body.
///
/// Safety: `out_info` points to writable `SidereonIauBodyInfo` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau_body_info(
    body: u32,
    out_info: *mut SidereonIauBodyInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau_body_info";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_info = c_try!(require_out(out_info, OP, "out_info"));
        *out_info = SidereonIauBodyInfo {
            body: 0,
            naif_id: 0,
            name: [0; SIDEREON_BODY_NAME_C_BYTES],
            iau_frame_name: [0; SIDEREON_BODY_NAME_C_BYTES],
            radii_km: [0.0; 3],
            is_retrograde: false,
            positive_longitude_sense: 0,
            frame: SidereonBodyFixedFrame::default(),
        };
        let core_body = c_try!(iau_body_from_c(OP, body));
        *out_info = SidereonIauBodyInfo {
            body,
            naif_id: core_body.naif_id(),
            name: fixed_c_chars::<SIDEREON_BODY_NAME_C_BYTES>(core_body.name()),
            iau_frame_name: fixed_c_chars::<SIDEREON_BODY_NAME_C_BYTES>(core_body.iau_frame_name()),
            radii_km: core_body.radii_km(),
            is_retrograde: core_body.is_retrograde(),
            positive_longitude_sense: longitude_sense_to_c(
                bf::PositiveLongitudeSense::for_iau_body(core_body),
            ),
            frame: body_fixed_frame_to_c(core_body.frame()),
        };
        SidereonStatus::Ok
    })
}

/// Evaluate IAU WGCCRE 2015 pole angles, prime meridian, and rates for `body`
/// at `et_tdb_s` (TDB seconds past J2000).
///
/// Safety: `out_angles` points to writable `SidereonIauOrientationAngles`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau_orientation_angles(
    body: u32,
    et_tdb_s: f64,
    out_angles: *mut SidereonIauOrientationAngles,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau_orientation_angles";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_angles = c_try!(require_out(out_angles, OP, "out_angles"));
        *out_angles = SidereonIauOrientationAngles::default();
        let core_body = c_try!(iau_body_from_c(OP, body));
        match bf::iau_orientation_angles(core_body, et_tdb_s) {
            Ok(angles) => {
                *out_angles = SidereonIauOrientationAngles {
                    body: iau_body_to_c(angles.body),
                    et_tdb_s: angles.et_tdb_s,
                    pole_ra_rad: angles.pole_ra_rad,
                    pole_dec_rad: angles.pole_dec_rad,
                    prime_meridian_rad: angles.prime_meridian_rad,
                    pole_ra_rate_rad_s: angles.pole_ra_rate_rad_s,
                    pole_dec_rate_rad_s: angles.pole_dec_rate_rad_s,
                    prime_meridian_rate_rad_s: angles.prime_meridian_rate_rad_s,
                    pole_ra_0_2pi_rad: angles.pole_ra_0_2pi_rad(),
                    prime_meridian_0_2pi_rad: angles.prime_meridian_0_2pi_rad(),
                };
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Evaluate the ICRF-to-body-fixed orientation and rate for `body` at
/// `et_tdb_s` (TDB seconds past J2000). Release the returned handle with
/// `sidereon_body_orientation_free`.
///
/// Safety: `out_orientation` points to writable `SidereonBodyOrientation*`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau_orientation(
    body: u32,
    et_tdb_s: f64,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau_orientation";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let core_body = c_try!(iau_body_from_c(OP, body));
        match bf::iau_orientation(core_body, et_tdb_s) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Look up `naif_body_id` in the IAU WGCCRE 2015 model table and evaluate its
/// orientation and rate at `et_tdb_s`. Release the returned handle with
/// `sidereon_body_orientation_free`.
///
/// Safety: `out_orientation` points to writable `SidereonBodyOrientation*`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_iau_orientation_by_naif_id(
    naif_body_id: i32,
    et_tdb_s: f64,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_iau_orientation_by_naif_id";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        match bf::iau_orientation_by_naif_id(naif_body_id, et_tdb_s) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

// --- NAIF binary PCK kernels -------------------------------------------------

/// Parse a NAIF binary PCK kernel (`.bpc`, DAF/PCK) from an in-memory byte
/// buffer. Release the returned handle with `sidereon_binary_pck_free`.
///
/// Safety: `data` points to `len` readable bytes; `out_pck` points to writable
/// `SidereonBinaryPck*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_from_bytes(
    data: *const u8,
    len: usize,
    out_pck: *mut *mut SidereonBinaryPck,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_from_bytes";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_pck = c_try!(require_out(out_pck, OP, "out_pck"));
        let bytes = require_slice(data, len, OP, "data").map(|s| s.to_vec());
        *out_pck = ptr::null_mut();
        let bytes = c_try!(bytes);
        match bf::BinaryPck::from_bytes(&bytes) {
            Ok(inner) => {
                write_boxed_handle(out_pck, SidereonBinaryPck { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Read and parse a NAIF binary PCK kernel from a UTF-8 filesystem path.
/// Release the returned handle with `sidereon_binary_pck_free`.
///
/// Safety: `path` is a null-terminated UTF-8 C string; `out_pck` points to
/// writable `SidereonBinaryPck*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_load(
    path: *const c_char,
    out_pck: *mut *mut SidereonBinaryPck,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_load";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_pck = c_try!(require_out(out_pck, OP, "out_pck"));
        *out_pck = ptr::null_mut();
        let path = c_try!(parse_c_string(OP, "path", path));
        match bf::BinaryPck::load(&path) {
            Ok(inner) => {
                write_boxed_handle(out_pck, SidereonBinaryPck { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Release a `SidereonBinaryPck` handle. Passing NULL is a no-op.
///
/// Safety: `pck` must be NULL or a live handle that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_free(pck: *mut SidereonBinaryPck) {
    ffi_boundary("sidereon_binary_pck_free", (), || {
        free_boxed(pck);
    });
}

/// Copy the parsed DAF file-record metadata from a `SidereonBinaryPck`.
///
/// Safety: `pck` is a live handle; `out_record` points to writable
/// `SidereonDafFileRecord` storage disjoint from `pck`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_file_record(
    pck: *const SidereonBinaryPck,
    out_record: *mut SidereonDafFileRecord,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_file_record";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_record = c_try!(require_out(out_record, OP, "out_record"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_record,
            "out_record",
            pck,
            "pck"
        ));
        *out_record = SidereonDafFileRecord {
            id_word: [0; SIDEREON_PCK_WORD_C_BYTES],
            file_type: [0; SIDEREON_PCK_WORD_C_BYTES],
            double_components: 0,
            integer_components: 0,
            internal_name: [0; SIDEREON_PCK_NAME_C_BYTES],
            forward_record: 0,
            backward_record: 0,
            free_address: 0,
            byte_order: 0,
            binary_format: [0; SIDEREON_PCK_WORD_C_BYTES],
        };
        let pck = c_try!(require_ref(pck, OP, "pck"));
        let fr = pck.inner.file_record();
        *out_record = daf_file_record_to_c(fr);
        SidereonStatus::Ok
    })
}

/// Copy the segment descriptors from a `SidereonBinaryPck` in DAF summary
/// order using the variable-length output contract.
///
/// Safety: `pck` is a live handle; `out_segments` points to `len` writable
/// entries or is NULL when `len == 0`; count pointers point to disjoint
/// writable `size_t` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_segments(
    pck: *const SidereonBinaryPck,
    out_segments: *mut SidereonPckSegmentDescriptor,
    len: usize,
    out_written: *mut usize,
    out_required: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_segments";
    clear_outputs!([out_written, out_required; out_segments => len], [pck]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        c_try!(init_copy_counts(OP, out_written, out_required));
        let pck = c_try!(require_ref(pck, OP, "pck"));
        let values: Vec<SidereonPckSegmentDescriptor> = pck
            .inner
            .segments()
            .iter()
            .map(|seg| SidereonPckSegmentDescriptor {
                name: fixed_c_chars::<SIDEREON_PCK_NAME_C_BYTES>(&seg.name),
                start_et: seg.start_et,
                stop_et: seg.stop_et,
                frame_id: seg.frame_id,
                base_frame_id: seg.base_frame_id,
                data_type: seg.data_type,
                start_address: seg.start_address,
                end_address: seg.end_address,
            })
            .collect();
        c_try!(copy_prefix_to_c(
            OP,
            "out_segments",
            &values,
            out_segments,
            len,
            out_written,
            out_required,
        ));
        SidereonStatus::Ok
    })
}

/// Evaluate the highest-priority segment covering `et_tdb_s` for `frame_id` in
/// its native `base_frame_id` (matching CSPICE `PCKMAT`).
///
/// Safety: `pck` is a live handle; `out_transform` points to writable storage
/// disjoint from `pck`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_raw_transform(
    pck: *const SidereonBinaryPck,
    frame_id: i32,
    et_tdb_s: f64,
    out_transform: *mut SidereonPckTransform,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_raw_transform";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_transform = c_try!(require_out(out_transform, OP, "out_transform"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_transform,
            "out_transform",
            pck,
            "pck"
        ));
        *out_transform = SidereonPckTransform::default();
        let pck = c_try!(require_ref(pck, OP, "pck"));
        match pck.inner.raw_transform(frame_id, et_tdb_s) {
            Ok(tf) => {
                *out_transform = pck_transform_to_c(tf);
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Evaluate ICRF/J2000 to body-fixed orientation for `frame_id` (associated
/// with `center_body_id`) at `et_tdb_s`. Release the returned handle with
/// `sidereon_body_orientation_free`.
///
/// Safety: `pck` is a live handle; `out_orientation` points to writable
/// `SidereonBodyOrientation*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_orientation(
    pck: *const SidereonBinaryPck,
    frame_id: i32,
    center_body_id: i32,
    et_tdb_s: f64,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_orientation";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let pck = c_try!(require_ref(pck, OP, "pck"));
        match pck.inner.orientation(frame_id, center_body_id, et_tdb_s) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Evaluate the rotation and rate from any NAIF built-in inertial frame
/// `inertial_frame_id` (`1..=21`) to `frame_id` at `et_tdb_s`.
///
/// Safety: `pck` is a live handle; `out_transform` points to writable storage
/// disjoint from `pck`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_transform_from_inertial_frame(
    pck: *const SidereonBinaryPck,
    frame_id: i32,
    inertial_frame_id: i32,
    et_tdb_s: f64,
    out_transform: *mut SidereonPckTransform,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_transform_from_inertial_frame";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_transform = c_try!(require_out(out_transform, OP, "out_transform"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_transform,
            "out_transform",
            pck,
            "pck"
        ));
        *out_transform = SidereonPckTransform::default();
        let pck = c_try!(require_ref(pck, OP, "pck"));
        match pck
            .inner
            .transform_from_inertial_frame(frame_id, inertial_frame_id, et_tdb_s)
        {
            Ok(tf) => {
                *out_transform = pck_transform_to_c(tf);
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Create an empty binary PCK kernel pool. Release with
/// `sidereon_binary_pck_kernels_free`.
///
/// Safety: `out_kernels` points to writable `SidereonBinaryPckKernels*`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_new(
    out_kernels: *mut *mut SidereonBinaryPckKernels,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_kernels_new";
    clear_outputs!([out_kernels], []);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_kernels = c_try!(require_out(out_kernels, OP, "out_kernels"));
        *out_kernels = ptr::null_mut();
        write_boxed_handle(
            out_kernels,
            SidereonBinaryPckKernels {
                inner: bf::BinaryPckKernels::new(),
            },
        );
        SidereonStatus::Ok
    })
}

/// Release a `SidereonBinaryPckKernels` pool. Passing NULL is a no-op.
///
/// Safety: `kernels` must be NULL or a live handle that has not been freed.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_free(kernels: *mut SidereonBinaryPckKernels) {
    ffi_boundary("sidereon_binary_pck_kernels_free", (), || {
        free_boxed(kernels);
    });
}

/// Append a cloned copy of `pck` to `kernels` with highest `PCKSFS` precedence.
/// The caller retains ownership of `pck`.
///
/// Safety: `kernels` and `pck` must be live handles; `kernels` requires
/// exclusive access for the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_push(
    kernels: *mut SidereonBinaryPckKernels,
    pck: *const SidereonBinaryPck,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_kernels_push";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let kernels = c_try!(require_mut(kernels, OP, "kernels"));
        let pck = c_try!(require_ref(pck, OP, "pck"));
        kernels.inner.push(pck.inner.clone());
        SidereonStatus::Ok
    })
}

/// Parse and append a binary PCK kernel from bytes to `kernels` with highest
/// precedence.
///
/// Safety: `kernels` is a live handle with exclusive access; `data` points to
/// `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_push_bytes(
    kernels: *mut SidereonBinaryPckKernels,
    data: *const u8,
    len: usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_kernels_push_bytes";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let kernels = c_try!(require_mut(kernels, OP, "kernels"));
        let bytes = c_try!(require_slice(data, len, OP, "data"));
        match kernels.inner.push_bytes(bytes) {
            Ok(()) => SidereonStatus::Ok,
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Read, parse, and append a binary PCK kernel file from a UTF-8 path to
/// `kernels` with highest precedence.
///
/// Safety: `kernels` is a live handle with exclusive access; `path` is a
/// null-terminated UTF-8 C string.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_load(
    kernels: *mut SidereonBinaryPckKernels,
    path: *const c_char,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_kernels_load";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let kernels = c_try!(require_mut(kernels, OP, "kernels"));
        let path = c_try!(parse_c_string(OP, "path", path));
        match kernels.inner.load(&path) {
            Ok(()) => SidereonStatus::Ok,
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Query the number of loaded kernels in a `SidereonBinaryPckKernels` pool.
///
/// Safety: `kernels` is a live handle; `out_len` points to writable `size_t`
/// storage disjoint from `kernels`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_len(
    kernels: *const SidereonBinaryPckKernels,
    out_len: *mut usize,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_kernels_len";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_len = c_try!(require_out(out_len, OP, "out_len"));
        c_try!(reject_output_overlaps_handle(
            OP, out_len, "out_len", kernels, "kernels"
        ));
        *out_len = 0;
        let kernels = c_try!(require_ref(kernels, OP, "kernels"));
        *out_len = kernels.inner.len();
        SidereonStatus::Ok
    })
}

/// Evaluate the highest-priority segment covering `et_tdb_s` for `frame_id` in
/// its native base frame across `kernels`.
///
/// Safety: `kernels` is a live handle; `out_transform` points to writable
/// storage disjoint from `kernels`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_raw_transform(
    kernels: *const SidereonBinaryPckKernels,
    frame_id: i32,
    et_tdb_s: f64,
    out_transform: *mut SidereonPckTransform,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_kernels_raw_transform";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_transform = c_try!(require_out(out_transform, OP, "out_transform"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_transform,
            "out_transform",
            kernels,
            "kernels"
        ));
        *out_transform = SidereonPckTransform::default();
        let kernels = c_try!(require_ref(kernels, OP, "kernels"));
        match kernels.inner.raw_transform(frame_id, et_tdb_s) {
            Ok(tf) => {
                *out_transform = pck_transform_to_c(tf);
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Evaluate ICRF/J2000 to body-fixed orientation for `frame_id` (associated
/// with `center_body_id`) at `et_tdb_s` across `kernels`. Release with
/// `sidereon_body_orientation_free`.
///
/// Safety: `kernels` is a live handle; `out_orientation` points to writable
/// `SidereonBodyOrientation*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_orientation(
    kernels: *const SidereonBinaryPckKernels,
    frame_id: i32,
    center_body_id: i32,
    et_tdb_s: f64,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_kernels_orientation";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let kernels = c_try!(require_ref(kernels, OP, "kernels"));
        match kernels
            .inner
            .orientation(frame_id, center_body_id, et_tdb_s)
        {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Evaluate the rotation and rate from any NAIF built-in inertial frame
/// `inertial_frame_id` (`1..=21`) to `frame_id` at `et_tdb_s` across `kernels`.
///
/// Safety: `kernels` is a live handle; `out_transform` points to writable
/// storage disjoint from `kernels`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_binary_pck_kernels_transform_from_inertial_frame(
    kernels: *const SidereonBinaryPckKernels,
    frame_id: i32,
    inertial_frame_id: i32,
    et_tdb_s: f64,
    out_transform: *mut SidereonPckTransform,
) -> SidereonStatus {
    const OP: &str = "sidereon_binary_pck_kernels_transform_from_inertial_frame";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_transform = c_try!(require_out(out_transform, OP, "out_transform"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_transform,
            "out_transform",
            kernels,
            "kernels"
        ));
        *out_transform = SidereonPckTransform::default();
        let kernels = c_try!(require_ref(kernels, OP, "kernels"));
        match kernels
            .inner
            .transform_from_inertial_frame(frame_id, inertial_frame_id, et_tdb_s)
        {
            Ok(tf) => {
                *out_transform = pck_transform_to_c(tf);
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

// --- Lunar PA / ME frames ----------------------------------------------------

/// Copy frame IDs, Euler angles (arcsec), and tagged frame descriptors for a
/// lunar ephemeris series (`SidereonMoonFrameSeries`).
///
/// Safety: `out_info` points to writable `SidereonMoonFrameSeriesInfo`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_frame_series_info(
    series: u32,
    out_info: *mut SidereonMoonFrameSeriesInfo,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_frame_series_info";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_info = c_try!(require_out(out_info, OP, "out_info"));
        *out_info = SidereonMoonFrameSeriesInfo::default();
        let core_series = c_try!(moon_series_from_c(OP, series));
        *out_info = SidereonMoonFrameSeriesInfo {
            series,
            pa_frame_id: core_series.pa_frame_id(),
            me_frame_id: core_series.me_frame_id(),
            me_to_pa_euler_arcsec: core_series.me_to_pa_euler_arcsec(),
            pa_frame: body_fixed_frame_to_c(core_series.pa_frame()),
            me_frame: body_fixed_frame_to_c(core_series.me_frame()),
        };
        SidereonStatus::Ok
    })
}

/// Copy the constant 3x3 rotation matrix transforming lunar Principal-Axis (PA)
/// vectors into Mean-Earth (ME) coordinates in row-major order (9 doubles).
///
/// Safety: `out_matrix` points to 9 writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_pa_to_me_matrix(
    series: u32,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_pa_to_me_matrix";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arr = c_try!(require_out_f64_array::<9>(out_matrix, OP, "out_matrix"));
        *out_arr = [0.0; 9];
        let core_series = c_try!(moon_series_from_c(OP, series));
        *out_arr = flatten_mat3(bf::moon_pa_to_me_matrix(core_series));
        SidereonStatus::Ok
    })
}

/// Copy the constant 3x3 rotation matrix transforming lunar Mean-Earth (ME)
/// vectors into Principal-Axis (PA) coordinates in row-major order (9 doubles).
///
/// Safety: `out_matrix` points to 9 writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_me_to_pa_matrix(
    series: u32,
    out_matrix: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_me_to_pa_matrix";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arr = c_try!(require_out_f64_array::<9>(out_matrix, OP, "out_matrix"));
        *out_arr = [0.0; 9];
        let core_series = c_try!(moon_series_from_c(OP, series));
        *out_arr = flatten_mat3(bf::moon_me_to_pa_matrix(core_series));
        SidereonStatus::Ok
    })
}

/// Rotate a lunar Principal-Axis position into the matching Mean-Earth frame.
/// Rejects positions in any frame other than `MoonPa` with `frame_mismatch`.
///
/// Safety: `position` points to a readable `SidereonBodyFixedPositionKm`;
/// `out_position` points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_pa_to_me_position(
    position: *const SidereonBodyFixedPositionKm,
    out_position: *mut SidereonBodyFixedPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_pa_to_me_position";
    clear_outputs!([out_position], [position]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        let position = *c_try!(require_ref(position, OP, "position"));
        *out_position = SidereonBodyFixedPositionKm::default();
        let core_pos = c_try!(body_fixed_position_from_c(OP, &position));
        match bf::moon_pa_to_me_position(core_pos) {
            Ok(val) => {
                *out_position = body_fixed_position_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Rotate a lunar Mean-Earth position into the matching Principal-Axis frame.
/// Rejects positions in any frame other than `MoonMe` with `frame_mismatch`.
///
/// Safety: `position` points to a readable `SidereonBodyFixedPositionKm`;
/// `out_position` points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_me_to_pa_position(
    position: *const SidereonBodyFixedPositionKm,
    out_position: *mut SidereonBodyFixedPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_me_to_pa_position";
    clear_outputs!([out_position], [position]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        let position = *c_try!(require_ref(position, OP, "position"));
        *out_position = SidereonBodyFixedPositionKm::default();
        let core_pos = c_try!(body_fixed_position_from_c(OP, &position));
        match bf::moon_me_to_pa_position(core_pos) {
            Ok(val) => {
                *out_position = body_fixed_position_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Rotate a lunar Principal-Axis state into the matching Mean-Earth frame.
///
/// Safety: `state` points to a readable `SidereonBodyFixedStateKm`; `out_state`
/// points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_pa_to_me_state(
    state: *const SidereonBodyFixedStateKm,
    out_state: *mut SidereonBodyFixedStateKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_pa_to_me_state";
    clear_outputs!([out_state], [state]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_state = c_try!(require_out(out_state, OP, "out_state"));
        let state = *c_try!(require_ref(state, OP, "state"));
        *out_state = SidereonBodyFixedStateKm::default();
        let core_state = c_try!(body_fixed_state_from_c(OP, &state));
        match bf::moon_pa_to_me_state(core_state) {
            Ok(val) => {
                *out_state = body_fixed_state_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Rotate a lunar Mean-Earth state into the matching Principal-Axis frame.
///
/// Safety: `state` points to a readable `SidereonBodyFixedStateKm`; `out_state`
/// points to writable storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_me_to_pa_state(
    state: *const SidereonBodyFixedStateKm,
    out_state: *mut SidereonBodyFixedStateKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_me_to_pa_state";
    clear_outputs!([out_state], [state]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_state = c_try!(require_out(out_state, OP, "out_state"));
        let state = *c_try!(require_ref(state, OP, "state"));
        *out_state = SidereonBodyFixedStateKm::default();
        let core_state = c_try!(body_fixed_state_from_c(OP, &state));
        match bf::moon_me_to_pa_state(core_state) {
            Ok(val) => {
                *out_state = body_fixed_state_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Compose an ICRF-to-`MoonPa` orientation with the fixed PA-to-ME rotation to
/// obtain the ICRF-to-`MoonMe` orientation. Release with
/// `sidereon_body_orientation_free`.
///
/// Safety: `pa_orientation` is a live handle; `out_orientation` points to
/// writable `SidereonBodyOrientation*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_pa_to_me_orientation(
    pa_orientation: *const SidereonBodyOrientation,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_pa_to_me_orientation";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let pa_orientation = c_try!(require_ref(pa_orientation, OP, "pa_orientation"));
        match bf::moon_pa_to_me_orientation(&pa_orientation.inner) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Compose an ICRF-to-`MoonMe` orientation with the fixed ME-to-PA rotation to
/// obtain the ICRF-to-`MoonPa` orientation. Release with
/// `sidereon_body_orientation_free`.
///
/// Safety: `me_orientation` is a live handle; `out_orientation` points to
/// writable `SidereonBodyOrientation*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_me_to_pa_orientation(
    me_orientation: *const SidereonBodyOrientation,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_me_to_pa_orientation";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let me_orientation = c_try!(require_ref(me_orientation, OP, "me_orientation"));
        match bf::moon_me_to_pa_orientation(&me_orientation.inner) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Evaluate ICRF-to-lunar Principal-Axis (`MoonPa`) orientation directly from
/// a binary PCK kernel. Release with `sidereon_body_orientation_free`.
///
/// Safety: `pck` is a live handle; `out_orientation` points to writable
/// `SidereonBodyOrientation*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_pa_orientation_from_pck(
    pck: *const SidereonBinaryPck,
    series: u32,
    et_tdb_s: f64,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_pa_orientation_from_pck";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let pck = c_try!(require_ref(pck, OP, "pck"));
        let core_series = c_try!(moon_series_from_c(OP, series));
        match bf::moon_pa_orientation_from_pck(&pck.inner, core_series, et_tdb_s) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Evaluate ICRF-to-lunar Mean-Earth (`MoonMe`) orientation from a binary PCK
/// kernel. Release with `sidereon_body_orientation_free`.
///
/// Safety: `pck` is a live handle; `out_orientation` points to writable
/// `SidereonBodyOrientation*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_me_orientation_from_pck(
    pck: *const SidereonBinaryPck,
    series: u32,
    et_tdb_s: f64,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_me_orientation_from_pck";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let pck = c_try!(require_ref(pck, OP, "pck"));
        let core_series = c_try!(moon_series_from_c(OP, series));
        match bf::moon_me_orientation_from_pck(&pck.inner, core_series, et_tdb_s) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Evaluate ICRF-to-lunar Principal-Axis (`MoonPa`) orientation from a binary
/// PCK kernel pool. Release with `sidereon_body_orientation_free`.
///
/// Safety: `kernels` is a live handle; `out_orientation` points to writable
/// `SidereonBodyOrientation*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_pa_orientation_from_kernels(
    kernels: *const SidereonBinaryPckKernels,
    series: u32,
    et_tdb_s: f64,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_pa_orientation_from_kernels";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let kernels = c_try!(require_ref(kernels, OP, "kernels"));
        let core_series = c_try!(moon_series_from_c(OP, series));
        match bf::moon_pa_orientation_from_kernels(&kernels.inner, core_series, et_tdb_s) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

/// Evaluate ICRF-to-lunar Mean-Earth (`MoonMe`) orientation from a binary PCK
/// kernel pool. Release with `sidereon_body_orientation_free`.
///
/// Safety: `kernels` is a live handle; `out_orientation` points to writable
/// `SidereonBodyOrientation*` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_moon_me_orientation_from_kernels(
    kernels: *const SidereonBinaryPckKernels,
    series: u32,
    et_tdb_s: f64,
    out_orientation: *mut *mut SidereonBodyOrientation,
) -> SidereonStatus {
    const OP: &str = "sidereon_moon_me_orientation_from_kernels";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_orientation = c_try!(require_out(out_orientation, OP, "out_orientation"));
        *out_orientation = ptr::null_mut();
        let kernels = c_try!(require_ref(kernels, OP, "kernels"));
        let core_series = c_try!(moon_series_from_c(OP, series));
        match bf::moon_me_orientation_from_kernels(&kernels.inner, core_series, et_tdb_s) {
            Ok(inner) => {
                write_boxed_handle(out_orientation, SidereonBodyOrientation { inner });
                SidereonStatus::Ok
            }
            Err(err) => map_pck_error(OP, err),
        }
    })
}

// --- Ellipsoids, planetocentric, planetographic, sub-observer, illumination --

/// Construct a validated triaxial ellipsoid with positive finite semi-axes.
///
/// Safety: `out_ellipsoid` points to writable `SidereonBodyEllipsoid`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_triaxial(
    a_km: f64,
    b_km: f64,
    c_km: f64,
    out_ellipsoid: *mut SidereonBodyEllipsoid,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_triaxial";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_ellipsoid = c_try!(require_out(out_ellipsoid, OP, "out_ellipsoid"));
        *out_ellipsoid = SidereonBodyEllipsoid::default();
        match bf::BodyEllipsoid::triaxial(a_km, b_km, c_km) {
            Ok(ell) => {
                *out_ellipsoid = body_ellipsoid_to_c(ell);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct a validated spherical ellipsoid with `a = b = c = radius_km`.
///
/// Safety: `out_ellipsoid` points to writable `SidereonBodyEllipsoid`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_sphere(
    radius_km: f64,
    out_ellipsoid: *mut SidereonBodyEllipsoid,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_sphere";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_ellipsoid = c_try!(require_out(out_ellipsoid, OP, "out_ellipsoid"));
        *out_ellipsoid = SidereonBodyEllipsoid::default();
        match bf::BodyEllipsoid::sphere(radius_km) {
            Ok(ell) => {
                *out_ellipsoid = body_ellipsoid_to_c(ell);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct a validated biaxial ellipsoid with `a = b = equatorial_radius_km`
/// and `c = polar_radius_km`.
///
/// Safety: `out_ellipsoid` points to writable `SidereonBodyEllipsoid`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_oblate(
    equatorial_radius_km: f64,
    polar_radius_km: f64,
    out_ellipsoid: *mut SidereonBodyEllipsoid,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_oblate";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_ellipsoid = c_try!(require_out(out_ellipsoid, OP, "out_ellipsoid"));
        *out_ellipsoid = SidereonBodyEllipsoid::default();
        match bf::BodyEllipsoid::oblate(equatorial_radius_km, polar_radius_km) {
            Ok(ell) => {
                *out_ellipsoid = body_ellipsoid_to_c(ell);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct a validated biaxial ellipsoid from equatorial radius and
/// flattening `f` (`f < 1.0`), matching SPICELIB `GEOREC`/`RECGEO`.
///
/// Safety: `out_ellipsoid` points to writable `SidereonBodyEllipsoid`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_from_flattening(
    equatorial_radius_km: f64,
    flattening: f64,
    out_ellipsoid: *mut SidereonBodyEllipsoid,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_from_flattening";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_ellipsoid = c_try!(require_out(out_ellipsoid, OP, "out_ellipsoid"));
        *out_ellipsoid = SidereonBodyEllipsoid::default();
        match bf::BodyEllipsoid::from_flattening(equatorial_radius_km, flattening) {
            Ok(ell) => {
                *out_ellipsoid = body_ellipsoid_to_c(ell);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct the reference ellipsoid for an IAU body from `pck00011.tpc` radii.
///
/// Safety: `out_ellipsoid` points to writable `SidereonBodyEllipsoid`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_from_iau_body(
    body: u32,
    out_ellipsoid: *mut SidereonBodyEllipsoid,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_from_iau_body";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_ellipsoid = c_try!(require_out(out_ellipsoid, OP, "out_ellipsoid"));
        *out_ellipsoid = SidereonBodyEllipsoid::default();
        let core_body = c_try!(iau_body_from_c(OP, body));
        *out_ellipsoid = body_ellipsoid_to_c(bf::BodyEllipsoid::from_iau_body(core_body));
        SidereonStatus::Ok
    })
}

/// Report whether `ellipsoid` is biaxial (`a_km == b_km`).
///
/// Safety: `ellipsoid` points to readable `SidereonBodyEllipsoid`;
/// `out_is_biaxial` points to writable `bool`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_is_biaxial(
    ellipsoid: *const SidereonBodyEllipsoid,
    out_is_biaxial: *mut bool,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_is_biaxial";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_is_biaxial = c_try!(require_out(out_is_biaxial, OP, "out_is_biaxial"));
        *out_is_biaxial = false;
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        *out_is_biaxial = core_ell.is_biaxial();
        SidereonStatus::Ok
    })
}

/// Compute the polar flattening `(a_km - c_km) / a_km` of `ellipsoid`.
///
/// Safety: `ellipsoid` points to readable `SidereonBodyEllipsoid`;
/// `out_flattening` points to writable `double`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_flattening(
    ellipsoid: *const SidereonBodyEllipsoid,
    out_flattening: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_flattening";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_flattening = c_try!(require_out(out_flattening, OP, "out_flattening"));
        *out_flattening = 0.0;
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        *out_flattening = core_ell.flattening();
        SidereonStatus::Ok
    })
}

/// Compute the outward unit surface normal at `surface_point_km` on `ellipsoid`,
/// matching SPICELIB `SURFNM` bit for bit.
///
/// Safety: `ellipsoid` is readable; `surface_point_km` and `out_normal` each
/// point to 3 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_surface_normal(
    ellipsoid: *const SidereonBodyEllipsoid,
    surface_point_km: *const f64,
    out_normal: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_surface_normal";
    clear_outputs!([out_normal => 3], [ellipsoid, surface_point_km => 3]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arr = c_try!(require_out_f64_array::<3>(out_normal, OP, "out_normal"));
        let pt = c_try!(read_vec3(OP, "surface_point_km", surface_point_km));
        *out_arr = [0.0; 3];
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        match core_ell.surface_normal(pt) {
            Ok(n) => {
                *out_arr = n;
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Compute the nearest point on `ellipsoid` and signed altitude (km) of
/// `point_km`, matching SPICELIB `NEARPT` bit for bit.
///
/// Safety: `ellipsoid` is readable; `point_km` and `out_nearest_km` each point
/// to 3 doubles; `out_altitude_km` points to a disjoint writable double.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_nearest_point(
    ellipsoid: *const SidereonBodyEllipsoid,
    point_km: *const f64,
    out_nearest_km: *mut f64,
    out_altitude_km: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_nearest_point";
    clear_outputs!([out_nearest_km => 3, out_altitude_km], [ellipsoid, point_km => 3]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let outputs = [
            if !out_nearest_km.is_null() {
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_nearest_km,
                        3,
                        "out_nearest_km"
                    )),
                    "out_nearest_km",
                ))
            } else {
                None
            },
            if !out_altitude_km.is_null() {
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_altitude_km,
                        1,
                        "out_altitude_km"
                    )),
                    "out_altitude_km",
                ))
            } else {
                None
            },
        ];
        c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        let out_nearest = c_try!(require_out_f64_array::<3>(
            out_nearest_km,
            OP,
            "out_nearest_km"
        ));
        let out_alt = c_try!(require_out(out_altitude_km, OP, "out_altitude_km"));
        let pt = c_try!(read_vec3(OP, "point_km", point_km));
        *out_nearest = [0.0; 3];
        *out_alt = 0.0;
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        match core_ell.nearest_point(pt) {
            Ok((nearest, alt)) => {
                *out_nearest = nearest;
                *out_alt = alt;
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Project a non-zero body-fixed vector radially onto `ellipsoid`, matching
/// SPICELIB `EDPNT` bit for bit.
///
/// Safety: `ellipsoid` is readable; `direction_km` and `out_surface_km` each
/// point to 3 doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_surface_point_at_direction(
    ellipsoid: *const SidereonBodyEllipsoid,
    direction_km: *const f64,
    out_surface_km: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_surface_point_at_direction";
    clear_outputs!([out_surface_km => 3], [ellipsoid, direction_km => 3]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arr = c_try!(require_out_f64_array::<3>(
            out_surface_km,
            OP,
            "out_surface_km"
        ));
        let dir = c_try!(read_vec3(OP, "direction_km", direction_km));
        *out_arr = [0.0; 3];
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        match core_ell.surface_point_at_direction(dir) {
            Ok(pt) => {
                *out_arr = pt;
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// First intersection of a ray starting at `origin_km` in direction
/// `direction_km` with `ellipsoid`, matching SPICELIB `SURFPT` bit for bit.
/// Sets `*out_hit = false` and clears `out_point_km` when the ray misses.
///
/// Safety: `ellipsoid` is readable; `origin_km`, `direction_km`, and
/// `out_point_km` each point to 3 doubles; `out_hit` points to a disjoint bool.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_ellipsoid_surface_intercept(
    ellipsoid: *const SidereonBodyEllipsoid,
    origin_km: *const f64,
    direction_km: *const f64,
    out_hit: *mut bool,
    out_point_km: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_ellipsoid_surface_intercept";
    clear_outputs!([out_hit, out_point_km => 3], [ellipsoid, origin_km => 3, direction_km => 3]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let outputs = [
            if !out_hit.is_null() {
                Some((
                    c_try!(checked_output_range(OP, out_hit, 1, "out_hit")),
                    "out_hit",
                ))
            } else {
                None
            },
            if !out_point_km.is_null() {
                Some((
                    c_try!(checked_output_range(OP, out_point_km, 3, "out_point_km")),
                    "out_point_km",
                ))
            } else {
                None
            },
        ];
        c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        let out_hit = c_try!(require_out(out_hit, OP, "out_hit"));
        let out_pt = c_try!(require_out_f64_array::<3>(out_point_km, OP, "out_point_km"));
        let orig = c_try!(read_vec3(OP, "origin_km", origin_km));
        let dir = c_try!(read_vec3(OP, "direction_km", direction_km));
        *out_hit = false;
        *out_pt = [0.0; 3];
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        match core_ell.surface_intercept(orig, dir) {
            Ok(Some(pt)) => {
                *out_hit = true;
                *out_pt = pt;
                SidereonStatus::Ok
            }
            Ok(None) => SidereonStatus::Ok,
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Query the standard IAU/SPICE planetographic positive-longitude sense for an
/// IAU body.
///
/// Safety: `out_sense` points to writable `uint32_t` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_positive_longitude_sense_for_iau_body(
    body: u32,
    out_sense: *mut u32,
) -> SidereonStatus {
    const OP: &str = "sidereon_positive_longitude_sense_for_iau_body";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_sense = c_try!(require_out(out_sense, OP, "out_sense"));
        *out_sense = 0;
        let core_body = c_try!(iau_body_from_c(OP, body));
        *out_sense = longitude_sense_to_c(bf::PositiveLongitudeSense::for_iau_body(core_body));
        SidereonStatus::Ok
    })
}

/// Sign factor (`+1.0` for East, `-1.0` for West) for a
/// `SidereonPositiveLongitudeSense`.
///
/// Safety: `out_sign` points to writable `double` storage.
#[no_mangle]
pub unsafe extern "C" fn sidereon_positive_longitude_sense_sign(
    sense: u32,
    out_sign: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_positive_longitude_sense_sign";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_sign = c_try!(require_out(out_sign, OP, "out_sign"));
        *out_sign = 0.0;
        let core_sense = c_try!(longitude_sense_from_c(OP, sense));
        *out_sign = core_sense.sign();
        SidereonStatus::Ok
    })
}

/// Construct validated planetocentric coordinates from radians and kilometres.
///
/// Safety: `out_coords` points to writable `SidereonPlanetocentricPosition`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetocentric_from_radians(
    longitude_east_rad: f64,
    latitude_rad: f64,
    radius_km: f64,
    out_coords: *mut SidereonPlanetocentricPosition,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetocentric_from_radians";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_coords = c_try!(require_out(out_coords, OP, "out_coords"));
        *out_coords = SidereonPlanetocentricPosition::default();
        match bf::PlanetocentricPosition::from_radians(longitude_east_rad, latitude_rad, radius_km)
        {
            Ok(val) => {
                *out_coords = planetocentric_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct validated planetocentric coordinates from degrees and kilometres.
///
/// Safety: `out_coords` points to writable `SidereonPlanetocentricPosition`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetocentric_from_degrees(
    longitude_east_deg: f64,
    latitude_deg: f64,
    radius_km: f64,
    out_coords: *mut SidereonPlanetocentricPosition,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetocentric_from_degrees";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_coords = c_try!(require_out(out_coords, OP, "out_coords"));
        *out_coords = SidereonPlanetocentricPosition::default();
        match bf::PlanetocentricPosition::from_degrees(longitude_east_deg, latitude_deg, radius_km)
        {
            Ok(val) => {
                *out_coords = planetocentric_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Convert planetocentric longitude and latitude from radians to degrees using
/// the engine's accessors.
///
/// Safety: `coords` is readable; `out_longitude_east_deg` and
/// `out_latitude_deg` point to disjoint writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetocentric_degrees(
    coords: *const SidereonPlanetocentricPosition,
    out_longitude_east_deg: *mut f64,
    out_latitude_deg: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetocentric_degrees";
    clear_outputs!([out_longitude_east_deg, out_latitude_deg], [coords]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let outputs = [
            if !out_longitude_east_deg.is_null() {
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_longitude_east_deg,
                        1,
                        "out_longitude_east_deg"
                    )),
                    "out_longitude_east_deg",
                ))
            } else {
                None
            },
            if !out_latitude_deg.is_null() {
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_latitude_deg,
                        1,
                        "out_latitude_deg"
                    )),
                    "out_latitude_deg",
                ))
            } else {
                None
            },
        ];
        c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        let out_lon = c_try!(require_out(
            out_longitude_east_deg,
            OP,
            "out_longitude_east_deg"
        ));
        let out_lat = c_try!(require_out(out_latitude_deg, OP, "out_latitude_deg"));
        *out_lon = 0.0;
        *out_lat = 0.0;
        let coords = c_try!(require_ref(coords, OP, "coords"));
        let core_coords = c_try!(planetocentric_from_c(OP, coords));
        *out_lon = core_coords.longitude_east_deg();
        *out_lat = core_coords.latitude_deg();
        SidereonStatus::Ok
    })
}

/// Convert planetocentric coordinates to a tagged body-fixed Cartesian
/// position, matching SPICELIB `LATREC` bit for bit.
///
/// Safety: `frame`, `coords` are readable; `out_position` points to writable
/// `SidereonBodyFixedPositionKm`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetocentric_to_body_fixed(
    frame: *const SidereonBodyFixedFrame,
    coords: *const SidereonPlanetocentricPosition,
    out_position: *mut SidereonBodyFixedPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetocentric_to_body_fixed";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        *out_position = SidereonBodyFixedPositionKm::default();
        let frame = c_try!(require_ref(frame, OP, "frame"));
        let core_frame = c_try!(body_fixed_frame_from_c(OP, frame));
        let coords = c_try!(require_ref(coords, OP, "coords"));
        let core_coords = c_try!(planetocentric_from_c(OP, coords));
        match bf::planetocentric_to_body_fixed(core_frame, core_coords) {
            Ok(pos) => {
                *out_position = body_fixed_position_to_c(pos);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Convert a tagged body-fixed Cartesian position to planetocentric
/// coordinates, matching SPICELIB `RECLAT` bit for bit.
///
/// Safety: `position` is readable; `out_coords` points to writable
/// `SidereonPlanetocentricPosition`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_to_planetocentric(
    position: *const SidereonBodyFixedPositionKm,
    out_coords: *mut SidereonPlanetocentricPosition,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_to_planetocentric";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_coords = c_try!(require_out(out_coords, OP, "out_coords"));
        *out_coords = SidereonPlanetocentricPosition::default();
        let position = c_try!(require_ref(position, OP, "position"));
        let core_pos = c_try!(body_fixed_position_from_c(OP, position));
        match bf::body_fixed_to_planetocentric(core_pos) {
            Ok(val) => {
                *out_coords = planetocentric_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Convert planetocentric `(longitude_east_rad, latitude_rad)` on the surface
/// of `ellipsoid` to a tagged body-fixed Cartesian position, matching SPICELIB
/// `SRFREC` bit for bit.
///
/// Safety: `frame` and `ellipsoid` are readable; `out_position` points to
/// writable `SidereonBodyFixedPositionKm`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetocentric_surface_to_body_fixed(
    frame: *const SidereonBodyFixedFrame,
    ellipsoid: *const SidereonBodyEllipsoid,
    longitude_east_rad: f64,
    latitude_rad: f64,
    out_position: *mut SidereonBodyFixedPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetocentric_surface_to_body_fixed";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        *out_position = SidereonBodyFixedPositionKm::default();
        let frame = c_try!(require_ref(frame, OP, "frame"));
        let core_frame = c_try!(body_fixed_frame_from_c(OP, frame));
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        match bf::planetocentric_surface_to_body_fixed(
            core_frame,
            core_ell,
            longitude_east_rad,
            latitude_rad,
        ) {
            Ok(pos) => {
                *out_position = body_fixed_position_to_c(pos);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct validated planetographic coordinates from radians and kilometres.
///
/// Safety: `out_coords` points to writable `SidereonPlanetographicPosition`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetographic_from_radians(
    longitude_rad: f64,
    latitude_rad: f64,
    altitude_km: f64,
    longitude_sense: u32,
    out_coords: *mut SidereonPlanetographicPosition,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetographic_from_radians";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_coords = c_try!(require_out(out_coords, OP, "out_coords"));
        *out_coords = SidereonPlanetographicPosition::default();
        let sense = c_try!(longitude_sense_from_c(OP, longitude_sense));
        match bf::PlanetographicPosition::from_radians(
            longitude_rad,
            latitude_rad,
            altitude_km,
            sense,
        ) {
            Ok(val) => {
                *out_coords = planetographic_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct validated planetographic coordinates from degrees and kilometres.
///
/// Safety: `out_coords` points to writable `SidereonPlanetographicPosition`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetographic_from_degrees(
    longitude_deg: f64,
    latitude_deg: f64,
    altitude_km: f64,
    longitude_sense: u32,
    out_coords: *mut SidereonPlanetographicPosition,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetographic_from_degrees";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_coords = c_try!(require_out(out_coords, OP, "out_coords"));
        *out_coords = SidereonPlanetographicPosition::default();
        let sense = c_try!(longitude_sense_from_c(OP, longitude_sense));
        match bf::PlanetographicPosition::from_degrees(
            longitude_deg,
            latitude_deg,
            altitude_km,
            sense,
        ) {
            Ok(val) => {
                *out_coords = planetographic_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Convert planetographic longitude and latitude from radians to degrees using
/// the engine's accessors.
///
/// Safety: `coords` is readable; `out_longitude_deg` and `out_latitude_deg`
/// point to disjoint writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetographic_degrees(
    coords: *const SidereonPlanetographicPosition,
    out_longitude_deg: *mut f64,
    out_latitude_deg: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetographic_degrees";
    clear_outputs!([out_longitude_deg, out_latitude_deg], [coords]);
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let outputs = [
            if !out_longitude_deg.is_null() {
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_longitude_deg,
                        1,
                        "out_longitude_deg"
                    )),
                    "out_longitude_deg",
                ))
            } else {
                None
            },
            if !out_latitude_deg.is_null() {
                Some((
                    c_try!(checked_output_range(
                        OP,
                        out_latitude_deg,
                        1,
                        "out_latitude_deg"
                    )),
                    "out_latitude_deg",
                ))
            } else {
                None
            },
        ];
        c_try!(reject_overlapping_optional_outputs(OP, &outputs));
        let out_lon = c_try!(require_out(out_longitude_deg, OP, "out_longitude_deg"));
        let out_lat = c_try!(require_out(out_latitude_deg, OP, "out_latitude_deg"));
        *out_lon = 0.0;
        *out_lat = 0.0;
        let coords = c_try!(require_ref(coords, OP, "coords"));
        let core_coords = c_try!(planetographic_from_c(OP, coords));
        *out_lon = core_coords.longitude_deg();
        *out_lat = core_coords.latitude_deg();
        SidereonStatus::Ok
    })
}

/// Convert planetographic coordinates on `ellipsoid` to a tagged body-fixed
/// Cartesian position, matching SPICELIB `PGRREC`/`GEOREC` on biaxial bodies
/// and extending via the exact Gauss map to triaxial bodies.
///
/// Safety: `frame`, `ellipsoid`, and `coords` are readable; `out_position`
/// points to writable `SidereonBodyFixedPositionKm`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_planetographic_to_body_fixed(
    frame: *const SidereonBodyFixedFrame,
    ellipsoid: *const SidereonBodyEllipsoid,
    coords: *const SidereonPlanetographicPosition,
    out_position: *mut SidereonBodyFixedPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_planetographic_to_body_fixed";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        *out_position = SidereonBodyFixedPositionKm::default();
        let frame = c_try!(require_ref(frame, OP, "frame"));
        let core_frame = c_try!(body_fixed_frame_from_c(OP, frame));
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        let coords = c_try!(require_ref(coords, OP, "coords"));
        let core_coords = c_try!(planetographic_from_c(OP, coords));
        match bf::planetographic_to_body_fixed(core_frame, core_ell, core_coords) {
            Ok(pos) => {
                *out_position = body_fixed_position_to_c(pos);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Convert a tagged body-fixed Cartesian position to planetographic
/// coordinates on `ellipsoid` with the given `longitude_sense`.
///
/// Safety: `position` and `ellipsoid` are readable; `out_coords` points to
/// writable `SidereonPlanetographicPosition`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_fixed_to_planetographic(
    position: *const SidereonBodyFixedPositionKm,
    ellipsoid: *const SidereonBodyEllipsoid,
    longitude_sense: u32,
    out_coords: *mut SidereonPlanetographicPosition,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_fixed_to_planetographic";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_coords = c_try!(require_out(out_coords, OP, "out_coords"));
        *out_coords = SidereonPlanetographicPosition::default();
        let position = c_try!(require_ref(position, OP, "position"));
        let core_pos = c_try!(body_fixed_position_from_c(OP, position));
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        let sense = c_try!(longitude_sense_from_c(OP, longitude_sense));
        match bf::body_fixed_to_planetographic(core_pos, core_ell, sense) {
            Ok(val) => {
                *out_coords = planetographic_to_c(val);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Compute the geometric sub-observer point on `ellipsoid` for an observer at
/// `observer_position`, matching SPICELIB `SUBPNT` (`NONE`) bit for bit.
///
/// Safety: `ellipsoid` and `observer_position` are readable; `out_result`
/// points to writable `SidereonSubPointResult`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_sub_observer_point_on_body(
    ellipsoid: *const SidereonBodyEllipsoid,
    observer_position: *const SidereonBodyFixedPositionKm,
    method: u32,
    out_result: *mut SidereonSubPointResult,
) -> SidereonStatus {
    const OP: &str = "sidereon_sub_observer_point_on_body";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_result = c_try!(require_out(out_result, OP, "out_result"));
        *out_result = SidereonSubPointResult::default();
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        let observer_position = c_try!(require_ref(observer_position, OP, "observer_position"));
        let core_obs = c_try!(body_fixed_position_from_c(OP, observer_position));
        let core_method = c_try!(sub_point_method_from_c(OP, method));
        match bf::sub_observer_point_on_body(core_ell, core_obs, core_method) {
            Ok(res) => {
                *out_result = SidereonSubPointResult {
                    surface_point: body_fixed_position_to_c(res.surface_point),
                    observer_to_surface_km: res.observer_to_surface_km,
                    range_km: res.range_km,
                    altitude_km: res.altitude_km,
                    surface_normal: res.surface_normal,
                };
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Compute geometric surface illumination angles (phase, incidence, emission)
/// at `surface_point` on `ellipsoid`, matching SPICELIB `ILUMIN` (`NONE`) bit
/// for bit. All three positions must carry the same `SidereonBodyFixedFrame`.
///
/// Safety: all input pointers are readable; `out_angles` points to writable
/// `SidereonIlluminationAngles`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_surface_illumination_angles(
    ellipsoid: *const SidereonBodyEllipsoid,
    surface_point: *const SidereonBodyFixedPositionKm,
    observer_position: *const SidereonBodyFixedPositionKm,
    illuminator_position: *const SidereonBodyFixedPositionKm,
    out_angles: *mut SidereonIlluminationAngles,
) -> SidereonStatus {
    const OP: &str = "sidereon_surface_illumination_angles";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_angles = c_try!(require_out(out_angles, OP, "out_angles"));
        *out_angles = SidereonIlluminationAngles::default();
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        let sp = c_try!(require_ref(surface_point, OP, "surface_point"));
        let core_sp = c_try!(body_fixed_position_from_c(OP, sp));
        let obs = c_try!(require_ref(observer_position, OP, "observer_position"));
        let core_obs = c_try!(body_fixed_position_from_c(OP, obs));
        let illum = c_try!(require_ref(
            illuminator_position,
            OP,
            "illuminator_position"
        ));
        let core_illum = c_try!(body_fixed_position_from_c(OP, illum));
        match bf::surface_illumination_angles(core_ell, core_sp, core_obs, core_illum) {
            Ok(angles) => {
                *out_angles = SidereonIlluminationAngles {
                    phase_rad: angles.phase_rad,
                    incidence_rad: angles.incidence_rad,
                    emission_rad: angles.emission_rad,
                    phase_deg: angles.phase_deg(),
                    incidence_deg: angles.incidence_deg(),
                    emission_deg: angles.emission_deg(),
                    illuminator_elevation_deg: angles.illuminator_elevation_deg(),
                };
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

// --- Surface observer and target observations --------------------------------

/// Construct a surface observer from a tagged body-fixed Cartesian position.
///
/// Safety: `position` and `ellipsoid` are readable; `out_observer` points to
/// writable `SidereonBodySurfaceObserver`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_surface_observer_from_body_fixed(
    position: *const SidereonBodyFixedPositionKm,
    ellipsoid: *const SidereonBodyEllipsoid,
    out_observer: *mut SidereonBodySurfaceObserver,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_surface_observer_from_body_fixed";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_observer = c_try!(require_out(out_observer, OP, "out_observer"));
        *out_observer = SidereonBodySurfaceObserver::default();
        let position = c_try!(require_ref(position, OP, "position"));
        let core_pos = c_try!(body_fixed_position_from_c(OP, position));
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        match bf::BodySurfaceObserver::from_body_fixed(core_pos, core_ell) {
            Ok(obs) => {
                *out_observer = surface_observer_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct a surface observer from planetographic coordinates on `ellipsoid`.
///
/// Safety: `frame`, `ellipsoid`, and `coords` are readable; `out_observer`
/// points to writable `SidereonBodySurfaceObserver`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_surface_observer_from_planetographic(
    frame: *const SidereonBodyFixedFrame,
    ellipsoid: *const SidereonBodyEllipsoid,
    coords: *const SidereonPlanetographicPosition,
    out_observer: *mut SidereonBodySurfaceObserver,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_surface_observer_from_planetographic";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_observer = c_try!(require_out(out_observer, OP, "out_observer"));
        *out_observer = SidereonBodySurfaceObserver::default();
        let frame = c_try!(require_ref(frame, OP, "frame"));
        let core_frame = c_try!(body_fixed_frame_from_c(OP, frame));
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        let coords = c_try!(require_ref(coords, OP, "coords"));
        let core_coords = c_try!(planetographic_from_c(OP, coords));
        match bf::BodySurfaceObserver::from_planetographic(core_frame, core_ell, core_coords) {
            Ok(obs) => {
                *out_observer = surface_observer_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Construct a surface observer from planetocentric coordinates.
///
/// Safety: `frame`, `ellipsoid`, and `coords` are readable; `out_observer`
/// points to writable `SidereonBodySurfaceObserver`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_surface_observer_from_planetocentric(
    frame: *const SidereonBodyFixedFrame,
    ellipsoid: *const SidereonBodyEllipsoid,
    coords: *const SidereonPlanetocentricPosition,
    out_observer: *mut SidereonBodySurfaceObserver,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_surface_observer_from_planetocentric";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_observer = c_try!(require_out(out_observer, OP, "out_observer"));
        *out_observer = SidereonBodySurfaceObserver::default();
        let frame = c_try!(require_ref(frame, OP, "frame"));
        let core_frame = c_try!(body_fixed_frame_from_c(OP, frame));
        let ell = c_try!(require_ref(ellipsoid, OP, "ellipsoid"));
        let core_ell = c_try!(body_ellipsoid_from_c(OP, ell));
        let coords = c_try!(require_ref(coords, OP, "coords"));
        let core_coords = c_try!(planetocentric_from_c(OP, coords));
        match bf::BodySurfaceObserver::from_planetocentric(core_frame, core_ell, core_coords) {
            Ok(obs) => {
                *out_observer = surface_observer_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Extract the tagged body-fixed position of a `SidereonBodySurfaceObserver`.
///
/// Safety: `observer` is readable; `out_position` points to writable
/// `SidereonBodyFixedPositionKm`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_surface_observer_position(
    observer: *const SidereonBodySurfaceObserver,
    out_position: *mut SidereonBodyFixedPositionKm,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_surface_observer_position";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_position = c_try!(require_out(out_position, OP, "out_position"));
        *out_position = SidereonBodyFixedPositionKm::default();
        let observer = c_try!(require_ref(observer, OP, "observer"));
        let core_obs = c_try!(surface_observer_from_c(OP, observer, false));
        *out_position = body_fixed_position_to_c(core_obs.position());
        SidereonStatus::Ok
    })
}

/// Compute the outward unit surface normal at `observer`'s sub-observer point.
///
/// Safety: `observer` is readable; `out_normal` points to 3 writable doubles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_surface_observer_surface_normal(
    observer: *const SidereonBodySurfaceObserver,
    out_normal: *mut f64,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_surface_observer_surface_normal";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_arr = c_try!(require_out_f64_array::<3>(out_normal, OP, "out_normal"));
        *out_arr = [0.0; 3];
        let observer = c_try!(require_ref(observer, OP, "observer"));
        let core_obs = c_try!(surface_observer_from_c(OP, observer, false));
        match core_obs.surface_normal() {
            Ok(n) => {
                *out_arr = n;
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Compute the local East-North-Up orthonormal basis at `observer`'s site.
///
/// Safety: `observer` is readable; `out_basis` points to writable
/// `SidereonLocalEnuBasis`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_surface_observer_local_enu_basis(
    observer: *const SidereonBodySurfaceObserver,
    out_basis: *mut SidereonLocalEnuBasis,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_surface_observer_local_enu_basis";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_basis = c_try!(require_out(out_basis, OP, "out_basis"));
        *out_basis = SidereonLocalEnuBasis::default();
        let observer = c_try!(require_ref(observer, OP, "observer"));
        let core_obs = c_try!(surface_observer_from_c(OP, observer, false));
        match core_obs.local_enu_basis() {
            Ok(basis) => {
                *out_basis = SidereonLocalEnuBasis {
                    east: basis.east,
                    north: basis.north,
                    up: basis.up,
                };
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Compute geometric topocentric azimuth, elevation, and range from `observer`
/// to `target` in the same body-fixed frame. Rejects cross-frame targets with
/// a typed `frame_mismatch` error.
///
/// Safety: `observer` and `target` are readable; `out_look_angle` points to
/// writable `SidereonBodySurfaceLookAngle`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_body_surface_observer_look_angle_from_body_fixed(
    observer: *const SidereonBodySurfaceObserver,
    target: *const SidereonBodyFixedPositionKm,
    out_look_angle: *mut SidereonBodySurfaceLookAngle,
) -> SidereonStatus {
    const OP: &str = "sidereon_body_surface_observer_look_angle_from_body_fixed";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_look_angle = c_try!(require_out(out_look_angle, OP, "out_look_angle"));
        *out_look_angle = SidereonBodySurfaceLookAngle::default();
        let observer = c_try!(require_ref(observer, OP, "observer"));
        let core_obs = c_try!(surface_observer_from_c(OP, observer, false));
        let target = c_try!(require_ref(target, OP, "target"));
        let core_target = c_try!(body_fixed_position_from_c(OP, target));
        match core_obs.look_angle_from_body_fixed(core_target) {
            Ok(la) => {
                *out_look_angle = look_angle_to_c(la);
                SidereonStatus::Ok
            }
            Err(err) => map_body_frame_error(OP, err),
        }
    })
}

/// Default options for `sidereon_observe_from_body_surface_*` (light time,
/// solar deflection, and stellar aberration all enabled).
#[no_mangle]
pub extern "C" fn sidereon_body_observe_options_v1_default() -> SidereonBodyObserveOptionsV1 {
    let opts = bf::BodyObserveOptions::default();
    SidereonBodyObserveOptionsV1 {
        abi_version: SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI,
        light_time: opts.light_time,
        deflection: opts.deflection,
        aberration: opts.aberration,
    }
}

/// Pure geometric options for `sidereon_observe_from_body_surface_*` (all
/// corrections disabled).
#[no_mangle]
pub extern "C" fn sidereon_body_observe_options_v1_geometric() -> SidereonBodyObserveOptionsV1 {
    let opts = bf::BodyObserveOptions::geometric();
    SidereonBodyObserveOptionsV1 {
        abi_version: SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI,
        light_time: opts.light_time,
        deflection: opts.deflection,
        aberration: opts.aberration,
    }
}

/// Astrometric options for `sidereon_observe_from_body_surface_*` (light time
/// enabled; deflection and aberration disabled).
#[no_mangle]
pub extern "C" fn sidereon_body_observe_options_v1_astrometric() -> SidereonBodyObserveOptionsV1 {
    let opts = bf::BodyObserveOptions::astrometric();
    SidereonBodyObserveOptionsV1 {
        abi_version: SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI,
        light_time: opts.light_time,
        deflection: opts.deflection,
        aberration: opts.aberration,
    }
}

/// Observe a target body queried by NAIF ID from a single SPK kernel as seen
/// from a surface observer at `orientation`'s epoch. Pass NULL for `options`
/// to use default options (light time, solar deflection, and stellar
/// aberration enabled). Composed observer speeds `>= c / 2` return a typed
/// `observer_speed_exceeds_limit` error in
/// `SIDEREON_ENGINE_ERROR_FAMILY_BODY_OBSERVE`.
///
/// Safety: `observer`, `orientation`, and `spk` must be live/readable;
/// `options` is NULL or readable; `out_observation` points to writable storage
/// disjoint from `orientation` and `spk`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_from_body_surface_spk(
    observer: *const SidereonBodySurfaceObserver,
    orientation: *const SidereonBodyOrientation,
    spk: *const SidereonSpk,
    target_naif_id: i32,
    options: *const SidereonBodyObserveOptionsV1,
    out_observation: *mut SidereonBodySurfaceObservation,
) -> SidereonStatus {
    const OP: &str = "sidereon_observe_from_body_surface_spk";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_obs = c_try!(require_out(out_observation, OP, "out_observation"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_obs,
            "out_observation",
            orientation,
            "orientation"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_obs,
            "out_observation",
            spk,
            "spk"
        ));
        *out_obs = SidereonBodySurfaceObservation::default();
        let observer = c_try!(require_ref(observer, OP, "observer"));
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let spk = c_try!(require_ref(spk, OP, "spk"));
        let core_opts = c_try!(observe_options_from_c(OP, options));
        let core_observer = c_try!(surface_observer_from_c(OP, observer, true));
        match bf::observe_from_body_surface(
            &core_observer,
            &orientation.inner,
            bf::BodyTarget::Spk {
                kernel: &spk.inner,
                naif_id: target_naif_id,
            },
            core_opts,
        ) {
            Ok(obs) => {
                *out_obs = observation_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_body_observe_error(OP, err),
        }
    })
}

/// Observe a target body queried by NAIF ID from an ordered stack of SPK
/// kernels (later kernels take precedence, matching NAIF `SPKSFS`). Pass NULL
/// for `options` to use defaults.
///
/// Safety: `observer` and `orientation` are live/readable; `spk_kernels`
/// points to `spk_kernel_count` non-null `const SidereonSpk*` pointers (or is
/// NULL when `spk_kernel_count == 0`); `options` is NULL or readable;
/// `out_observation` points to writable storage disjoint from handles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_from_body_surface_spk_kernels(
    observer: *const SidereonBodySurfaceObserver,
    orientation: *const SidereonBodyOrientation,
    spk_kernels: *const *const SidereonSpk,
    spk_kernel_count: usize,
    target_naif_id: i32,
    options: *const SidereonBodyObserveOptionsV1,
    out_observation: *mut SidereonBodySurfaceObservation,
) -> SidereonStatus {
    const OP: &str = "sidereon_observe_from_body_surface_spk_kernels";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_obs = c_try!(require_out(out_observation, OP, "out_observation"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_obs,
            "out_observation",
            orientation,
            "orientation"
        ));
        *out_obs = SidereonBodySurfaceObservation::default();
        let observer = c_try!(require_ref(observer, OP, "observer"));
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let kernel_ptrs = c_try!(require_slice(
            spk_kernels,
            spk_kernel_count,
            OP,
            "spk_kernels"
        ));
        let core_opts = c_try!(observe_options_from_c(OP, options));
        let mut stack = SpkKernels::new();
        for (idx, &kptr) in kernel_ptrs.iter().enumerate() {
            if kptr.is_null() {
                set_last_error(format!("{OP}: spk_kernels[{idx}] is NULL"));
                return SidereonStatus::NullPointer;
            }
            c_try!(reject_output_overlaps_handle(
                OP,
                out_obs,
                "out_observation",
                kptr,
                "spk_kernels"
            ));
            stack.push((*kptr).inner.clone());
        }
        let core_observer = c_try!(surface_observer_from_c(OP, observer, true));
        match bf::observe_from_body_surface(
            &core_observer,
            &orientation.inner,
            bf::BodyTarget::SpkKernels {
                kernels: &stack,
                naif_id: target_naif_id,
            },
            core_opts,
        ) {
            Ok(obs) => {
                *out_obs = observation_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_body_observe_error(OP, err),
        }
    })
}

/// Observe a target given by its SSB-centered ICRF/J2000 state at the
/// observation epoch (extrapolated at constant velocity during light time),
/// using `spk` for the observer host body and Sun. Pass NULL for `options` to
/// use defaults.
///
/// Safety: `observer`, `orientation`, and `spk` are live/readable;
/// `target_position_km` and `target_velocity_km_s` each point to 3 doubles;
/// `options` is NULL or readable; `out_observation` is writable and disjoint
/// from handles.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_from_body_surface_barycentric_state(
    observer: *const SidereonBodySurfaceObserver,
    orientation: *const SidereonBodyOrientation,
    spk: *const SidereonSpk,
    target_position_km: *const f64,
    target_velocity_km_s: *const f64,
    options: *const SidereonBodyObserveOptionsV1,
    out_observation: *mut SidereonBodySurfaceObservation,
) -> SidereonStatus {
    const OP: &str = "sidereon_observe_from_body_surface_barycentric_state";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_obs = c_try!(require_out(out_observation, OP, "out_observation"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_obs,
            "out_observation",
            orientation,
            "orientation"
        ));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_obs,
            "out_observation",
            spk,
            "spk"
        ));
        *out_obs = SidereonBodySurfaceObservation::default();
        let observer = c_try!(require_ref(observer, OP, "observer"));
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let spk = c_try!(require_ref(spk, OP, "spk"));
        let pos = c_try!(read_vec3(OP, "target_position_km", target_position_km));
        let vel = c_try!(read_vec3(OP, "target_velocity_km_s", target_velocity_km_s));
        let core_opts = c_try!(observe_options_from_c(OP, options));
        let core_observer = c_try!(surface_observer_from_c(OP, observer, true));
        match bf::observe_from_body_surface(
            &core_observer,
            &orientation.inner,
            bf::BodyTarget::BarycentricState {
                kernel: &spk.inner,
                position_km: pos,
                velocity_km_s: vel,
            },
            core_opts,
        ) {
            Ok(obs) => {
                *out_obs = observation_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_body_observe_error(OP, err),
        }
    })
}

/// Observe a target using caller-supplied SSB-centered ICRF/J2000 states for
/// the observer host body, target, and optional Sun (no SPK kernel required).
/// Pass NULL for `sun_position_km` when no Sun position is supplied, and NULL
/// for `options` to use defaults.
///
/// Safety: `observer` and `orientation` are live/readable; the four state
/// pointers each point to 3 readable doubles; `sun_position_km` is NULL or
/// points to 3 readable doubles; `options` is NULL or readable;
/// `out_observation` points to writable storage disjoint from `orientation`.
#[no_mangle]
pub unsafe extern "C" fn sidereon_observe_from_body_surface_direct(
    observer: *const SidereonBodySurfaceObserver,
    orientation: *const SidereonBodyOrientation,
    observer_body_position_km: *const f64,
    observer_body_velocity_km_s: *const f64,
    target_position_km: *const f64,
    target_velocity_km_s: *const f64,
    sun_position_km: *const f64,
    options: *const SidereonBodyObserveOptionsV1,
    out_observation: *mut SidereonBodySurfaceObservation,
) -> SidereonStatus {
    const OP: &str = "sidereon_observe_from_body_surface_direct";
    engine_error_operation_boundary(OP, SidereonStatus::Panic, || {
        let out_obs = c_try!(require_out(out_observation, OP, "out_observation"));
        c_try!(reject_output_overlaps_handle(
            OP,
            out_obs,
            "out_observation",
            orientation,
            "orientation"
        ));
        *out_obs = SidereonBodySurfaceObservation::default();
        let observer = c_try!(require_ref(observer, OP, "observer"));
        let orientation = c_try!(require_ref(orientation, OP, "orientation"));
        let obs_pos = c_try!(read_vec3(
            OP,
            "observer_body_position_km",
            observer_body_position_km
        ));
        let obs_vel = c_try!(read_vec3(
            OP,
            "observer_body_velocity_km_s",
            observer_body_velocity_km_s
        ));
        let tgt_pos = c_try!(read_vec3(OP, "target_position_km", target_position_km));
        let tgt_vel = c_try!(read_vec3(OP, "target_velocity_km_s", target_velocity_km_s));
        let sun_pos = if sun_position_km.is_null() {
            None
        } else {
            Some(c_try!(read_vec3(OP, "sun_position_km", sun_position_km)))
        };
        let core_opts = c_try!(observe_options_from_c(OP, options));
        let core_observer = c_try!(surface_observer_from_c(OP, observer, true));
        match bf::observe_from_body_surface(
            &core_observer,
            &orientation.inner,
            bf::BodyTarget::DirectBarycentricStates {
                observer_body_position_km: obs_pos,
                observer_body_velocity_km_s: obs_vel,
                target_position_km: tgt_pos,
                target_velocity_km_s: tgt_vel,
                sun_position_km: sun_pos,
            },
            core_opts,
        ) {
            Ok(obs) => {
                *out_obs = observation_to_c(obs);
                SidereonStatus::Ok
            }
            Err(err) => map_body_observe_error(OP, err),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine_error::{
        clear_engine_error, sidereon_last_engine_error_info, sidereon_last_engine_error_payload,
        SidereonEngineErrorFamily, SidereonEngineErrorInfo,
    };
    use crate::spk::{sidereon_spk_free, sidereon_spk_load};
    use serde_json::Value;

    const MOON_PA_440_BPC: &[u8] =
        include_bytes!("../tests/fixtures/body_frames/moon_pa_de440_excerpt.bpc");
    const MOON_PA_421_BPC: &[u8] =
        include_bytes!("../tests/fixtures/body_frames/moon_pa_de421_excerpt.bpc");
    const EARTH_ITRF93_BPC: &[u8] =
        include_bytes!("../tests/fixtures/body_frames/earth_itrf93_excerpt.bpc");
    const SYNTH_T3_BPC: &[u8] = include_bytes!("../tests/fixtures/body_frames/synthetic_type3.bpc");
    const SYNTH_T20_BPC: &[u8] =
        include_bytes!("../tests/fixtures/body_frames/synthetic_type20.bpc");
    const DE440S_BSP: &[u8] =
        include_bytes!("../tests/fixtures/body_frames/moon_mars_de440s_excerpt.bsp");

    fn read_last_engine_error() -> (SidereonEngineErrorFamily, Value) {
        let mut info = SidereonEngineErrorInfo {
            family: SidereonEngineErrorFamily::None,
            payload_len: 0,
        };
        assert_eq!(
            unsafe { sidereon_last_engine_error_info(&mut info) },
            SidereonStatus::Ok
        );
        if info.family == SidereonEngineErrorFamily::None {
            return (info.family, Value::Null);
        }
        let mut buf = vec![0u8; info.payload_len];
        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_last_engine_error_payload(
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, info.payload_len);
        let payload: Value = serde_json::from_slice(&buf).expect("valid JSON error payload");
        (info.family, payload)
    }

    fn assert_vec3_bits(actual: [f64; 3], expected: [f64; 3]) {
        assert_eq!(actual.map(f64::to_bits), expected.map(f64::to_bits));
    }

    fn assert_mat3_bits(actual: [[f64; 3]; 3], expected: [[f64; 3]; 3]) {
        for i in 0..3 {
            assert_vec3_bits(actual[i], expected[i]);
        }
    }

    fn assert_mat6_bits(actual: [[f64; 6]; 6], expected: [[f64; 6]; 6]) {
        for i in 0..6 {
            assert_eq!(actual[i].map(f64::to_bits), expected[i].map(f64::to_bits));
        }
    }

    #[test]
    fn iau_bodies_and_orientations_match_engine_bit_for_bit() {
        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe { sidereon_iau_body_all(ptr::null_mut(), 0, &mut written, &mut required) },
            SidereonStatus::Ok
        );
        assert_eq!(required, SIDEREON_IAU_BODY_COUNT);
        assert_eq!(required, bf::IauBody::ALL.len());
        let mut bodies = vec![0u32; required];
        assert_eq!(
            unsafe {
                sidereon_iau_body_all(
                    bodies.as_mut_ptr(),
                    bodies.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, bf::IauBody::ALL.len());

        let et = 755_000_000.5;
        for (&code, &core_body) in bodies.iter().zip(bf::IauBody::ALL.iter()) {
            let mut looked_up = 0u32;
            assert_eq!(
                unsafe { sidereon_iau_body_from_naif_id(core_body.naif_id(), &mut looked_up) },
                SidereonStatus::Ok
            );
            assert_eq!(looked_up, code);

            let mut info = std::mem::MaybeUninit::<SidereonIauBodyInfo>::uninit();
            assert_eq!(
                unsafe { sidereon_iau_body_info(code, info.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            let info = unsafe { info.assume_init() };
            assert_eq!(info.naif_id, core_body.naif_id());
            assert_eq!(info.is_retrograde, core_body.is_retrograde());
            assert_vec3_bits(info.radii_km, core_body.radii_km());
            let name = unsafe { CStr::from_ptr(info.name.as_ptr()) }
                .to_str()
                .unwrap();
            let frame_name = unsafe { CStr::from_ptr(info.iau_frame_name.as_ptr()) }
                .to_str()
                .unwrap();
            assert_eq!(name, core_body.name());
            assert_eq!(frame_name, core_body.iau_frame_name());

            let exp_angles = bf::iau_orientation_angles(core_body, et).unwrap();
            let mut got_angles = SidereonIauOrientationAngles::default();
            assert_eq!(
                unsafe { sidereon_iau_orientation_angles(code, et, &mut got_angles) },
                SidereonStatus::Ok
            );
            assert_eq!(
                got_angles.pole_ra_rad.to_bits(),
                exp_angles.pole_ra_rad.to_bits()
            );
            assert_eq!(
                got_angles.pole_dec_rad.to_bits(),
                exp_angles.pole_dec_rad.to_bits()
            );
            assert_eq!(
                got_angles.prime_meridian_rad.to_bits(),
                exp_angles.prime_meridian_rad.to_bits()
            );
            assert_eq!(
                got_angles.pole_ra_rate_rad_s.to_bits(),
                exp_angles.pole_ra_rate_rad_s.to_bits()
            );
            assert_eq!(
                got_angles.pole_dec_rate_rad_s.to_bits(),
                exp_angles.pole_dec_rate_rad_s.to_bits()
            );
            assert_eq!(
                got_angles.prime_meridian_rate_rad_s.to_bits(),
                exp_angles.prime_meridian_rate_rad_s.to_bits()
            );
            assert_eq!(
                got_angles.pole_ra_0_2pi_rad.to_bits(),
                exp_angles.pole_ra_0_2pi_rad().to_bits()
            );
            assert_eq!(
                got_angles.prime_meridian_0_2pi_rad.to_bits(),
                exp_angles.prime_meridian_0_2pi_rad().to_bits()
            );

            let exp_orient = bf::iau_orientation(core_body, et).unwrap();
            let mut orient: *mut SidereonBodyOrientation = ptr::null_mut();
            assert_eq!(
                unsafe { sidereon_iau_orientation(code, et, &mut orient) },
                SidereonStatus::Ok
            );
            let mut oinfo = SidereonBodyOrientationInfo::default();
            assert_eq!(
                unsafe { sidereon_body_orientation_info(orient, &mut oinfo) },
                SidereonStatus::Ok
            );
            assert_eq!(oinfo.et_tdb_s.to_bits(), exp_orient.et_tdb_s.to_bits());
            assert_mat3_bits(
                oinfo.rotation_icrf_to_fixed,
                exp_orient.rotation_icrf_to_fixed,
            );
            assert_mat3_bits(
                oinfo.rotation_rate_icrf_to_fixed,
                exp_orient.rotation_rate_icrf_to_fixed,
            );
            let mut st6 = [0.0f64; 36];
            assert_eq!(
                unsafe { sidereon_body_orientation_state_transform_6x6(orient, st6.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            let exp_st6 = exp_orient.state_transform_6x6();
            for i in 0..6 {
                for j in 0..6 {
                    assert_eq!(st6[i * 6 + j].to_bits(), exp_st6[i][j].to_bits());
                }
            }
            let mut av_icrf = [0.0f64; 3];
            let mut av_fixed = [0.0f64; 3];
            assert_eq!(
                unsafe {
                    sidereon_body_orientation_angular_velocity_icrf_rad_s(
                        orient,
                        av_icrf.as_mut_ptr(),
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe {
                    sidereon_body_orientation_angular_velocity_fixed_rad_s(
                        orient,
                        av_fixed.as_mut_ptr(),
                    )
                },
                SidereonStatus::Ok
            );
            assert_vec3_bits(av_icrf, exp_orient.angular_velocity_icrf_rad_s());
            assert_vec3_bits(av_fixed, exp_orient.angular_velocity_fixed_rad_s());
            unsafe { sidereon_body_orientation_free(orient) };
        }

        // Lookup by NAIF ID and position/state transforms + frame/center mismatch errors.
        let mut mars_orient: *mut SidereonBodyOrientation = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_iau_orientation_by_naif_id(499, et, &mut mars_orient) },
            SidereonStatus::Ok
        );
        let core_mars = bf::iau_orientation(bf::IauBody::Mars, et).unwrap();

        let mut mars_frame = SidereonBodyFixedFrame::default();
        assert_eq!(
            unsafe { sidereon_body_fixed_frame_iau(SidereonIauBody::Mars as u32, &mut mars_frame) },
            SidereonStatus::Ok
        );
        let mut center_id = 0;
        assert_eq!(
            unsafe { sidereon_body_fixed_frame_center_body_id(&mars_frame, &mut center_id) },
            SidereonStatus::Ok
        );
        assert_eq!(center_id, 499);

        let r_in = [3396.19, -120.5, 450.25];
        let v_in = [-0.25, 1.75, 0.125];
        let mut fixed_pos = SidereonBodyFixedPositionKm::default();
        assert_eq!(
            unsafe {
                sidereon_body_fixed_position_km_new(&mars_frame, r_in.as_ptr(), &mut fixed_pos)
            },
            SidereonStatus::Ok
        );
        let mut icrf_pos = SidereonBodyInertialPositionKm::default();
        assert_eq!(
            unsafe {
                sidereon_body_orientation_body_fixed_to_icrf_position(
                    mars_orient,
                    &fixed_pos,
                    &mut icrf_pos,
                )
            },
            SidereonStatus::Ok
        );
        let exp_icrf_pos = core_mars
            .body_fixed_to_icrf_position(
                bf::BodyFixedPositionKm::new(bf::IauBody::Mars.frame(), r_in).unwrap(),
            )
            .unwrap();
        assert_eq!(icrf_pos.center_body_id, exp_icrf_pos.center_body_id);
        assert_vec3_bits(icrf_pos.position_km, exp_icrf_pos.position_km);

        let mut round_pos = SidereonBodyFixedPositionKm::default();
        assert_eq!(
            unsafe {
                sidereon_body_orientation_icrf_to_body_fixed_position(
                    mars_orient,
                    &icrf_pos,
                    &mut round_pos,
                )
            },
            SidereonStatus::Ok
        );
        let exp_round_pos = core_mars.icrf_to_body_fixed_position(exp_icrf_pos).unwrap();
        assert_vec3_bits(round_pos.position_km, exp_round_pos.position_km);

        let mut fixed_state = SidereonBodyFixedStateKm::default();
        assert_eq!(
            unsafe {
                sidereon_body_fixed_state_km_new(
                    &mars_frame,
                    r_in.as_ptr(),
                    v_in.as_ptr(),
                    &mut fixed_state,
                )
            },
            SidereonStatus::Ok
        );
        let mut icrf_state = SidereonBodyInertialStateKm::default();
        assert_eq!(
            unsafe {
                sidereon_body_orientation_body_fixed_to_icrf_state(
                    mars_orient,
                    &fixed_state,
                    &mut icrf_state,
                )
            },
            SidereonStatus::Ok
        );
        let exp_icrf_state = core_mars
            .body_fixed_to_icrf_state(
                bf::BodyFixedStateKm::new(bf::IauBody::Mars.frame(), r_in, v_in).unwrap(),
            )
            .unwrap();
        assert_vec3_bits(icrf_state.position_km, exp_icrf_state.position_km);
        assert_vec3_bits(icrf_state.velocity_km_s, exp_icrf_state.velocity_km_s);

        let mut round_state = SidereonBodyFixedStateKm::default();
        assert_eq!(
            unsafe {
                sidereon_body_orientation_icrf_to_body_fixed_state(
                    mars_orient,
                    &icrf_state,
                    &mut round_state,
                )
            },
            SidereonStatus::Ok
        );
        let exp_round_state = core_mars.icrf_to_body_fixed_state(exp_icrf_state).unwrap();
        assert_vec3_bits(round_state.position_km, exp_round_state.position_km);
        assert_vec3_bits(round_state.velocity_km_s, exp_round_state.velocity_km_s);

        // Mixing Moon frame into Mars orientation produces typed FrameMismatch error.
        let mut moon_frame = SidereonBodyFixedFrame::default();
        assert_eq!(
            unsafe { sidereon_body_fixed_frame_iau(SidereonIauBody::Moon as u32, &mut moon_frame) },
            SidereonStatus::Ok
        );
        let mut moon_pos = SidereonBodyFixedPositionKm::default();
        assert_eq!(
            unsafe {
                sidereon_body_fixed_position_km_new(&moon_frame, r_in.as_ptr(), &mut moon_pos)
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe {
                sidereon_body_orientation_body_fixed_to_icrf_position(
                    mars_orient,
                    &moon_pos,
                    &mut icrf_pos,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (fam, payload) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::BodyFrame);
        assert_eq!(payload["error"]["kind"], "frame_mismatch");
        assert_eq!(payload["error"]["fields"]["expected"]["naif_id"], 499);
        assert_eq!(payload["error"]["fields"]["actual"]["naif_id"], 301);

        // Wrong inertial center produces typed CenterMismatch error.
        let mut wrong_center = SidereonBodyInertialPositionKm::default();
        assert_eq!(
            unsafe {
                sidereon_body_inertial_position_km_new(301, r_in.as_ptr(), &mut wrong_center)
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe {
                sidereon_body_orientation_icrf_to_body_fixed_position(
                    mars_orient,
                    &wrong_center,
                    &mut round_pos,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (fam, payload) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::BodyFrame);
        assert_eq!(payload["error"]["kind"], "center_mismatch");
        assert_eq!(payload["error"]["fields"]["expected"], 499);
        assert_eq!(payload["error"]["fields"]["actual"], 301);

        // Unknown NAIF body ID returns typed UnknownBody error.
        let mut bad_orient: *mut SidereonBodyOrientation = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_iau_orientation_by_naif_id(999_999, et, &mut bad_orient) },
            SidereonStatus::InvalidArgument
        );
        assert!(bad_orient.is_null());
        let (fam, payload) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::BodyFrame);
        assert_eq!(payload["error"]["kind"], "unknown_body");
        assert_eq!(payload["error"]["fields"]["naif_id"], 999_999);

        unsafe { sidereon_body_orientation_free(mars_orient) };
    }

    #[test]
    fn binary_pck_and_moon_frames_match_engine_bit_for_bit() {
        let mut pck440: *mut SidereonBinaryPck = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_binary_pck_from_bytes(
                    MOON_PA_440_BPC.as_ptr(),
                    MOON_PA_440_BPC.len(),
                    &mut pck440,
                )
            },
            SidereonStatus::Ok
        );
        let core_pck440 = bf::BinaryPck::from_bytes(MOON_PA_440_BPC).unwrap();

        let mut fr = std::mem::MaybeUninit::<SidereonDafFileRecord>::uninit();
        assert_eq!(
            unsafe { sidereon_binary_pck_file_record(pck440, fr.as_mut_ptr()) },
            SidereonStatus::Ok
        );
        let fr = unsafe { fr.assume_init() };
        assert_eq!(
            unsafe { CStr::from_ptr(fr.id_word.as_ptr()) }
                .to_str()
                .unwrap(),
            core_pck440.file_record().id_word
        );
        assert_eq!(fr.double_components, 2);
        assert_eq!(fr.integer_components, 5);
        assert_eq!(fr.byte_order, SidereonDafByteOrder::LittleEndian as u32);

        let mut written = 0;
        let mut required = 0;
        assert_eq!(
            unsafe {
                sidereon_binary_pck_segments(
                    pck440,
                    ptr::null_mut(),
                    0,
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(required, core_pck440.segments().len());
        let mut segs = vec![
            SidereonPckSegmentDescriptor {
                name: [0; SIDEREON_PCK_NAME_C_BYTES],
                start_et: 0.0,
                stop_et: 0.0,
                frame_id: 0,
                base_frame_id: 0,
                data_type: 0,
                start_address: 0,
                end_address: 0,
            };
            required
        ];
        assert_eq!(
            unsafe {
                sidereon_binary_pck_segments(
                    pck440,
                    segs.as_mut_ptr(),
                    segs.len(),
                    &mut written,
                    &mut required,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(written, core_pck440.segments().len());
        assert_eq!(segs[0].frame_id, core_pck440.segments()[0].frame_id);
        assert_eq!(
            segs[0].start_et.to_bits(),
            core_pck440.segments()[0].start_et.to_bits()
        );

        // Earth ITRF93 in ECLIPJ2000 (17): raw_transform, transform_from_inertial_frame, orientation.
        let mut pck_earth: *mut SidereonBinaryPck = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_binary_pck_from_bytes(
                    EARTH_ITRF93_BPC.as_ptr(),
                    EARTH_ITRF93_BPC.len(),
                    &mut pck_earth,
                )
            },
            SidereonStatus::Ok
        );
        let core_earth = bf::BinaryPck::from_bytes(EARTH_ITRF93_BPC).unwrap();
        let et = 755_000_000.5;
        let mut raw_tf = SidereonPckTransform::default();
        assert_eq!(
            unsafe { sidereon_binary_pck_raw_transform(pck_earth, 3000, et, &mut raw_tf) },
            SidereonStatus::Ok
        );
        let exp_raw = core_earth.raw_transform(3000, et).unwrap();
        assert_eq!(raw_tf.base_frame_id, 17);
        assert_mat3_bits(raw_tf.rotation, exp_raw.rotation);
        assert_mat3_bits(raw_tf.rotation_rate, exp_raw.rotation_rate);
        assert_mat6_bits(raw_tf.state_transform_6x6, exp_raw.state_transform_6x6());
        assert_vec3_bits(
            raw_tf.angular_velocity_base_rad_s,
            exp_raw.angular_velocity_base_rad_s(),
        );

        let mut j2000_tf = SidereonPckTransform::default();
        assert_eq!(
            unsafe {
                sidereon_binary_pck_transform_from_inertial_frame(
                    pck_earth,
                    3000,
                    1,
                    et,
                    &mut j2000_tf,
                )
            },
            SidereonStatus::Ok
        );
        let exp_j2000 = core_earth
            .transform_from_inertial_frame(3000, 1, et)
            .unwrap();
        assert_mat3_bits(j2000_tf.rotation, exp_j2000.rotation);
        assert_mat3_bits(j2000_tf.rotation_rate, exp_j2000.rotation_rate);

        // Type 3 and Type 20 synthetic PCKs.
        for (bytes, frame_id) in [(SYNTH_T3_BPC, 31099), (SYNTH_T20_BPC, 31098)] {
            let core_pck = bf::BinaryPck::from_bytes(bytes).unwrap();
            let mid_et = 0.5 * (core_pck.segments()[0].start_et + core_pck.segments()[0].stop_et);
            let exp_o = core_pck.orientation(frame_id, 301, mid_et).unwrap();
            let mut pck: *mut SidereonBinaryPck = ptr::null_mut();
            assert_eq!(
                unsafe { sidereon_binary_pck_from_bytes(bytes.as_ptr(), bytes.len(), &mut pck) },
                SidereonStatus::Ok
            );
            let mut orient: *mut SidereonBodyOrientation = ptr::null_mut();
            assert_eq!(
                unsafe { sidereon_binary_pck_orientation(pck, frame_id, 301, mid_et, &mut orient) },
                SidereonStatus::Ok
            );
            let mut oinfo = SidereonBodyOrientationInfo::default();
            assert_eq!(
                unsafe { sidereon_body_orientation_info(orient, &mut oinfo) },
                SidereonStatus::Ok
            );
            assert_mat3_bits(oinfo.rotation_icrf_to_fixed, exp_o.rotation_icrf_to_fixed);
            assert_mat3_bits(
                oinfo.rotation_rate_icrf_to_fixed,
                exp_o.rotation_rate_icrf_to_fixed,
            );
            unsafe {
                sidereon_body_orientation_free(orient);
                sidereon_binary_pck_free(pck);
            }
        }

        // Kernel pool + lunar DE421/DE440 PA and ME transforms.
        let mut pool: *mut SidereonBinaryPckKernels = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_binary_pck_kernels_new(&mut pool) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe {
                sidereon_binary_pck_kernels_push_bytes(
                    pool,
                    MOON_PA_421_BPC.as_ptr(),
                    MOON_PA_421_BPC.len(),
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_binary_pck_kernels_push(pool, pck440) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe { sidereon_binary_pck_kernels_push(pool, pck_earth) },
            SidereonStatus::Ok
        );
        let mut pool_len = 0usize;
        assert_eq!(
            unsafe { sidereon_binary_pck_kernels_len(pool, &mut pool_len) },
            SidereonStatus::Ok
        );
        assert_eq!(pool_len, 3);

        let mut core_pool = bf::BinaryPckKernels::new();
        core_pool.push_bytes(MOON_PA_421_BPC).unwrap();
        core_pool.push_bytes(MOON_PA_440_BPC).unwrap();
        core_pool.push_bytes(EARTH_ITRF93_BPC).unwrap();

        for (c_series, core_series) in [
            (
                SidereonMoonFrameSeries::De421 as u32,
                bf::MoonFrameSeries::De421,
            ),
            (
                SidereonMoonFrameSeries::De440 as u32,
                bf::MoonFrameSeries::De440,
            ),
        ] {
            let mut sinfo = SidereonMoonFrameSeriesInfo::default();
            assert_eq!(
                unsafe { sidereon_moon_frame_series_info(c_series, &mut sinfo) },
                SidereonStatus::Ok
            );
            assert_eq!(sinfo.pa_frame_id, core_series.pa_frame_id());
            assert_eq!(sinfo.me_frame_id, core_series.me_frame_id());
            assert_vec3_bits(
                sinfo.me_to_pa_euler_arcsec,
                core_series.me_to_pa_euler_arcsec(),
            );

            let mut m_p2m = [0.0; 9];
            let mut m_m2p = [0.0; 9];
            assert_eq!(
                unsafe { sidereon_moon_pa_to_me_matrix(c_series, m_p2m.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_moon_me_to_pa_matrix(c_series, m_m2p.as_mut_ptr()) },
                SidereonStatus::Ok
            );
            assert_eq!(
                m_p2m.map(f64::to_bits),
                flatten_mat3(bf::moon_pa_to_me_matrix(core_series)).map(f64::to_bits)
            );
            assert_eq!(
                m_m2p.map(f64::to_bits),
                flatten_mat3(bf::moon_me_to_pa_matrix(core_series)).map(f64::to_bits)
            );

            let mut pa_o: *mut SidereonBodyOrientation = ptr::null_mut();
            let mut me_o: *mut SidereonBodyOrientation = ptr::null_mut();
            let mut me_from_pa: *mut SidereonBodyOrientation = ptr::null_mut();
            let mut pa_from_me: *mut SidereonBodyOrientation = ptr::null_mut();
            assert_eq!(
                unsafe { sidereon_moon_pa_orientation_from_kernels(pool, c_series, et, &mut pa_o) },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_moon_me_orientation_from_kernels(pool, c_series, et, &mut me_o) },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_moon_pa_to_me_orientation(pa_o, &mut me_from_pa) },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_moon_me_to_pa_orientation(me_o, &mut pa_from_me) },
                SidereonStatus::Ok
            );
            let exp_pa = bf::moon_pa_orientation_from_kernels(&core_pool, core_series, et).unwrap();
            let exp_me = bf::moon_me_orientation_from_kernels(&core_pool, core_series, et).unwrap();
            let mut pa_info = SidereonBodyOrientationInfo::default();
            let mut me_info = SidereonBodyOrientationInfo::default();
            let mut me2_info = SidereonBodyOrientationInfo::default();
            assert_eq!(
                unsafe { sidereon_body_orientation_info(pa_o, &mut pa_info) },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_body_orientation_info(me_o, &mut me_info) },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_body_orientation_info(me_from_pa, &mut me2_info) },
                SidereonStatus::Ok
            );
            assert_mat3_bits(
                pa_info.rotation_icrf_to_fixed,
                exp_pa.rotation_icrf_to_fixed,
            );
            assert_mat3_bits(
                me_info.rotation_icrf_to_fixed,
                exp_me.rotation_icrf_to_fixed,
            );
            assert_mat3_bits(
                me2_info.rotation_icrf_to_fixed,
                bf::moon_pa_to_me_orientation(&exp_pa)
                    .unwrap()
                    .rotation_icrf_to_fixed,
            );

            // Position & state PA <-> ME bit equality + frame mismatch refusal.
            let mut pa_pos = SidereonBodyFixedPositionKm::default();
            let mut me_pos = SidereonBodyFixedPositionKm::default();
            let mut back_pa = SidereonBodyFixedPositionKm::default();
            let v = [1737.4, -12.25, 45.5];
            let vel = [0.01, -0.02, 0.03];
            assert_eq!(
                unsafe {
                    sidereon_body_fixed_position_km_new(&sinfo.pa_frame, v.as_ptr(), &mut pa_pos)
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_moon_pa_to_me_position(&pa_pos, &mut me_pos) },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_moon_me_to_pa_position(&me_pos, &mut back_pa) },
                SidereonStatus::Ok
            );
            let exp_me_pos = bf::moon_pa_to_me_position(
                bf::BodyFixedPositionKm::new(core_series.pa_frame(), v).unwrap(),
            )
            .unwrap();
            assert_vec3_bits(me_pos.position_km, exp_me_pos.position_km);
            assert_vec3_bits(
                back_pa.position_km,
                bf::moon_me_to_pa_position(exp_me_pos).unwrap().position_km,
            );

            // Passing ME position to PA->ME returns FrameMismatch.
            assert_eq!(
                unsafe { sidereon_moon_pa_to_me_position(&me_pos, &mut back_pa) },
                SidereonStatus::InvalidArgument
            );
            let (fam, payload) = read_last_engine_error();
            assert_eq!(fam, SidereonEngineErrorFamily::BodyFrame);
            assert_eq!(payload["error"]["kind"], "frame_mismatch");

            let mut pa_st = SidereonBodyFixedStateKm::default();
            let mut me_st = SidereonBodyFixedStateKm::default();
            let mut back_st = SidereonBodyFixedStateKm::default();
            assert_eq!(
                unsafe {
                    sidereon_body_fixed_state_km_new(
                        &sinfo.pa_frame,
                        v.as_ptr(),
                        vel.as_ptr(),
                        &mut pa_st,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_moon_pa_to_me_state(&pa_st, &mut me_st) },
                SidereonStatus::Ok
            );
            assert_eq!(
                unsafe { sidereon_moon_me_to_pa_state(&me_st, &mut back_st) },
                SidereonStatus::Ok
            );
            let exp_me_st = bf::moon_pa_to_me_state(
                bf::BodyFixedStateKm::new(core_series.pa_frame(), v, vel).unwrap(),
            )
            .unwrap();
            assert_vec3_bits(me_st.position_km, exp_me_st.position_km);
            assert_vec3_bits(me_st.velocity_km_s, exp_me_st.velocity_km_s);

            unsafe {
                sidereon_body_orientation_free(pa_o);
                sidereon_body_orientation_free(me_o);
                sidereon_body_orientation_free(me_from_pa);
                sidereon_body_orientation_free(pa_from_me);
            }
        }

        // Single-PCK moon_pa / moon_me helpers + PCK error paths.
        let mut pa_single: *mut SidereonBodyOrientation = ptr::null_mut();
        let mut me_single: *mut SidereonBodyOrientation = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_moon_pa_orientation_from_pck(
                    pck440,
                    SidereonMoonFrameSeries::De440 as u32,
                    et,
                    &mut pa_single,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe {
                sidereon_moon_me_orientation_from_pck(
                    pck440,
                    SidereonMoonFrameSeries::De440 as u32,
                    et,
                    &mut me_single,
                )
            },
            SidereonStatus::Ok
        );
        // Coverage gap error on PCK.
        let mut gap_o: *mut SidereonBodyOrientation = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_binary_pck_orientation(pck440, 31008, 301, 1.0e15, &mut gap_o) },
            SidereonStatus::Solve
        );
        let (fam, payload) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::Pck);
        assert_eq!(payload["error"]["kind"], "coverage_gap");

        // Non-inertial frame rotation error on PCK.
        let mut bad_tf = SidereonPckTransform::default();
        assert_eq!(
            unsafe {
                sidereon_binary_pck_transform_from_inertial_frame(
                    pck_earth,
                    3000,
                    999,
                    et,
                    &mut bad_tf,
                )
            },
            SidereonStatus::Solve
        );
        let (fam, payload) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::Pck);
        assert_eq!(payload["error"]["kind"], "non_inertial_frame_rotation");

        unsafe {
            sidereon_body_orientation_free(pa_single);
            sidereon_body_orientation_free(me_single);
            sidereon_binary_pck_kernels_free(pool);
            sidereon_binary_pck_free(pck440);
            sidereon_binary_pck_free(pck_earth);
        }
    }

    #[test]
    fn surface_geometry_and_observations_match_engine_bit_for_bit() {
        // Ellipsoids (triaxial Phobos, biaxial Mars, spherical Moon) + coordinates + subpoint + illumination.
        let mut phobos_ell = SidereonBodyEllipsoid::default();
        assert_eq!(
            unsafe {
                sidereon_body_ellipsoid_from_iau_body(
                    SidereonIauBody::Phobos as u32,
                    &mut phobos_ell,
                )
            },
            SidereonStatus::Ok
        );
        let core_phobos = bf::BodyEllipsoid::from_iau_body(bf::IauBody::Phobos);
        assert_vec3_bits(
            [phobos_ell.a_km, phobos_ell.b_km, phobos_ell.c_km],
            core_phobos.radii_km(),
        );
        let mut biaxial = true;
        assert_eq!(
            unsafe { sidereon_body_ellipsoid_is_biaxial(&phobos_ell, &mut biaxial) },
            SidereonStatus::Ok
        );
        assert!(!biaxial);
        let mut flat = 0.0;
        assert_eq!(
            unsafe { sidereon_body_ellipsoid_flattening(&phobos_ell, &mut flat) },
            SidereonStatus::Ok
        );
        assert_eq!(flat.to_bits(), core_phobos.flattening().to_bits());

        // Triaxial planetographic round-trip (West sense on Phobos) and bit equality.
        let mut phobos_frame = SidereonBodyFixedFrame::default();
        assert_eq!(
            unsafe {
                sidereon_body_fixed_frame_iau(SidereonIauBody::Phobos as u32, &mut phobos_frame)
            },
            SidereonStatus::Ok
        );
        let mut phobos_sense = 0u32;
        assert_eq!(
            unsafe {
                sidereon_positive_longitude_sense_for_iau_body(
                    SidereonIauBody::Phobos as u32,
                    &mut phobos_sense,
                )
            },
            SidereonStatus::Ok
        );
        assert_eq!(phobos_sense, SidereonPositiveLongitudeSense::West as u32);
        let mut sense_sign = 0.0;
        assert_eq!(
            unsafe { sidereon_positive_longitude_sense_sign(phobos_sense, &mut sense_sign) },
            SidereonStatus::Ok
        );
        assert_eq!(sense_sign.to_bits(), (-1.0_f64).to_bits());

        let mut pgr = SidereonPlanetographicPosition::default();
        assert_eq!(
            unsafe {
                sidereon_planetographic_from_degrees(42.5, -18.25, 1.5, phobos_sense, &mut pgr)
            },
            SidereonStatus::Ok
        );
        let mut pgr_pos = SidereonBodyFixedPositionKm::default();
        assert_eq!(
            unsafe {
                sidereon_planetographic_to_body_fixed(
                    &phobos_frame,
                    &phobos_ell,
                    &pgr,
                    &mut pgr_pos,
                )
            },
            SidereonStatus::Ok
        );
        let core_pgr = bf::PlanetographicPosition::from_degrees(
            42.5,
            -18.25,
            1.5,
            bf::PositiveLongitudeSense::West,
        )
        .unwrap();
        let exp_pgr_pos =
            bf::planetographic_to_body_fixed(bf::IauBody::Phobos.frame(), core_phobos, core_pgr)
                .unwrap();
        assert_vec3_bits(pgr_pos.position_km, exp_pgr_pos.position_km);

        let mut pgr_back = SidereonPlanetographicPosition::default();
        assert_eq!(
            unsafe {
                sidereon_body_fixed_to_planetographic(
                    &pgr_pos,
                    &phobos_ell,
                    phobos_sense,
                    &mut pgr_back,
                )
            },
            SidereonStatus::Ok
        );
        let exp_pgr_back = bf::body_fixed_to_planetographic(
            exp_pgr_pos,
            core_phobos,
            bf::PositiveLongitudeSense::West,
        )
        .unwrap();
        assert_eq!(
            pgr_back.longitude_rad.to_bits(),
            exp_pgr_back.longitude_rad.to_bits()
        );
        assert_eq!(
            pgr_back.latitude_rad.to_bits(),
            exp_pgr_back.latitude_rad.to_bits()
        );
        assert_eq!(
            pgr_back.altitude_km.to_bits(),
            exp_pgr_back.altitude_km.to_bits()
        );

        // Planetocentric, surface projection, nearest point, surface normal, ray intercept, sub-observer, illumination.
        let mut pc = SidereonPlanetocentricPosition::default();
        assert_eq!(
            unsafe { sidereon_planetocentric_from_degrees(23.47315, 0.67416, 1737.4, &mut pc) },
            SidereonStatus::Ok
        );
        let mut moon_frame = SidereonBodyFixedFrame::default();
        assert_eq!(
            unsafe { sidereon_body_fixed_frame_iau(SidereonIauBody::Moon as u32, &mut moon_frame) },
            SidereonStatus::Ok
        );
        let mut pc_pos = SidereonBodyFixedPositionKm::default();
        assert_eq!(
            unsafe { sidereon_planetocentric_to_body_fixed(&moon_frame, &pc, &mut pc_pos) },
            SidereonStatus::Ok
        );
        let mut pc_back = SidereonPlanetocentricPosition::default();
        assert_eq!(
            unsafe { sidereon_body_fixed_to_planetocentric(&pc_pos, &mut pc_back) },
            SidereonStatus::Ok
        );
        let exp_pc_pos = bf::planetocentric_to_body_fixed(
            bf::IauBody::Moon.frame(),
            bf::PlanetocentricPosition::from_degrees(23.47315, 0.67416, 1737.4).unwrap(),
        )
        .unwrap();
        let exp_pc_back = bf::body_fixed_to_planetocentric(exp_pc_pos).unwrap();
        assert_vec3_bits(pc_pos.position_km, exp_pc_pos.position_km);
        assert_eq!(
            pc_back.longitude_east_rad.to_bits(),
            exp_pc_back.longitude_east_rad.to_bits()
        );

        let mut mars_ell = SidereonBodyEllipsoid::default();
        assert_eq!(
            unsafe {
                sidereon_body_ellipsoid_from_iau_body(SidereonIauBody::Mars as u32, &mut mars_ell)
            },
            SidereonStatus::Ok
        );
        let mut mars_frame = SidereonBodyFixedFrame::default();
        assert_eq!(
            unsafe { sidereon_body_fixed_frame_iau(SidereonIauBody::Mars as u32, &mut mars_frame) },
            SidereonStatus::Ok
        );
        let mut srf_pt = SidereonBodyFixedPositionKm::default();
        assert_eq!(
            unsafe {
                sidereon_planetocentric_surface_to_body_fixed(
                    &mars_frame,
                    &mars_ell,
                    0.5,
                    0.25,
                    &mut srf_pt,
                )
            },
            SidereonStatus::Ok
        );
        let core_mars_ell = bf::BodyEllipsoid::from_iau_body(bf::IauBody::Mars);
        let exp_srf_pt = bf::planetocentric_surface_to_body_fixed(
            bf::IauBody::Mars.frame(),
            core_mars_ell,
            0.5,
            0.25,
        )
        .unwrap();
        assert_vec3_bits(srf_pt.position_km, exp_srf_pt.position_km);

        let mut obs_pos = SidereonBodyFixedPositionKm::default();
        let obs_xyz = [4500.0, 2200.0, 1400.0];
        assert_eq!(
            unsafe {
                sidereon_body_fixed_position_km_new(&mars_frame, obs_xyz.as_ptr(), &mut obs_pos)
            },
            SidereonStatus::Ok
        );
        for (c_method, core_method) in [
            (
                SidereonSubPointMethod::NearPoint as u32,
                bf::SubPointMethod::NearPoint,
            ),
            (
                SidereonSubPointMethod::Intercept as u32,
                bf::SubPointMethod::Intercept,
            ),
        ] {
            let mut sub = SidereonSubPointResult::default();
            assert_eq!(
                unsafe {
                    sidereon_sub_observer_point_on_body(&mars_ell, &obs_pos, c_method, &mut sub)
                },
                SidereonStatus::Ok
            );
            let exp_sub = bf::sub_observer_point_on_body(
                core_mars_ell,
                bf::BodyFixedPositionKm::new(bf::IauBody::Mars.frame(), obs_xyz).unwrap(),
                core_method,
            )
            .unwrap();
            assert_vec3_bits(
                sub.surface_point.position_km,
                exp_sub.surface_point.position_km,
            );
            assert_vec3_bits(sub.observer_to_surface_km, exp_sub.observer_to_surface_km);
            assert_eq!(sub.range_km.to_bits(), exp_sub.range_km.to_bits());
            assert_eq!(sub.altitude_km.to_bits(), exp_sub.altitude_km.to_bits());
            assert_vec3_bits(sub.surface_normal, exp_sub.surface_normal);
        }

        let mut illum_pos = SidereonBodyFixedPositionKm::default();
        let illum_xyz = [1.5e8, 2.0e7, 5.0e7];
        assert_eq!(
            unsafe {
                sidereon_body_fixed_position_km_new(&mars_frame, illum_xyz.as_ptr(), &mut illum_pos)
            },
            SidereonStatus::Ok
        );
        let mut illum = SidereonIlluminationAngles::default();
        assert_eq!(
            unsafe {
                sidereon_surface_illumination_angles(
                    &mars_ell, &srf_pt, &obs_pos, &illum_pos, &mut illum,
                )
            },
            SidereonStatus::Ok
        );
        let exp_illum = bf::surface_illumination_angles(
            core_mars_ell,
            exp_srf_pt,
            bf::BodyFixedPositionKm::new(bf::IauBody::Mars.frame(), obs_xyz).unwrap(),
            bf::BodyFixedPositionKm::new(bf::IauBody::Mars.frame(), illum_xyz).unwrap(),
        )
        .unwrap();
        assert_eq!(illum.phase_rad.to_bits(), exp_illum.phase_rad.to_bits());
        assert_eq!(
            illum.incidence_rad.to_bits(),
            exp_illum.incidence_rad.to_bits()
        );
        assert_eq!(
            illum.emission_rad.to_bits(),
            exp_illum.emission_rad.to_bits()
        );
        assert_eq!(
            illum.illuminator_elevation_deg.to_bits(),
            exp_illum.illuminator_elevation_deg().to_bits()
        );

        // Ray intercept hit and miss.
        let mut hit = false;
        let mut hit_pt = [0.0; 3];
        let dir_in = [-obs_xyz[0], -obs_xyz[1], -obs_xyz[2]];
        assert_eq!(
            unsafe {
                sidereon_body_ellipsoid_surface_intercept(
                    &mars_ell,
                    obs_xyz.as_ptr(),
                    dir_in.as_ptr(),
                    &mut hit,
                    hit_pt.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert!(hit);
        assert_vec3_bits(
            hit_pt,
            core_mars_ell
                .surface_intercept(obs_xyz, dir_in)
                .unwrap()
                .unwrap(),
        );
        let dir_away = obs_xyz;
        assert_eq!(
            unsafe {
                sidereon_body_ellipsoid_surface_intercept(
                    &mars_ell,
                    obs_xyz.as_ptr(),
                    dir_away.as_ptr(),
                    &mut hit,
                    hit_pt.as_mut_ptr(),
                )
            },
            SidereonStatus::Ok
        );
        assert!(!hit);

        // Surface observer + all four BodyTarget observation paths + speed limit error.
        let mut moon_ell = SidereonBodyEllipsoid::default();
        assert_eq!(
            unsafe {
                sidereon_body_ellipsoid_from_iau_body(SidereonIauBody::Moon as u32, &mut moon_ell)
            },
            SidereonStatus::Ok
        );
        let mut apollo_pgr = SidereonPlanetographicPosition::default();
        assert_eq!(
            unsafe {
                sidereon_planetographic_from_degrees(
                    23.47315,
                    0.67416,
                    0.0,
                    SidereonPositiveLongitudeSense::East as u32,
                    &mut apollo_pgr,
                )
            },
            SidereonStatus::Ok
        );
        let mut moon_me_frame = SidereonBodyFixedFrame::default();
        assert_eq!(
            unsafe {
                sidereon_body_fixed_frame_moon_me(
                    SidereonMoonFrameSeries::De440 as u32,
                    &mut moon_me_frame,
                )
            },
            SidereonStatus::Ok
        );
        let mut observer = SidereonBodySurfaceObserver::default();
        assert_eq!(
            unsafe {
                sidereon_body_surface_observer_from_planetographic(
                    &moon_me_frame,
                    &moon_ell,
                    &apollo_pgr,
                    &mut observer,
                )
            },
            SidereonStatus::Ok
        );
        let core_observer = bf::BodySurfaceObserver::from_planetographic(
            bf::MoonFrameSeries::De440.me_frame(),
            bf::BodyEllipsoid::from_iau_body(bf::IauBody::Moon),
            bf::PlanetographicPosition::from_degrees(
                23.47315,
                0.67416,
                0.0,
                bf::PositiveLongitudeSense::East,
            )
            .unwrap(),
        )
        .unwrap();

        let mut enu = SidereonLocalEnuBasis::default();
        assert_eq!(
            unsafe { sidereon_body_surface_observer_local_enu_basis(&observer, &mut enu) },
            SidereonStatus::Ok
        );
        let exp_enu = core_observer.local_enu_basis().unwrap();
        assert_vec3_bits(enu.east, exp_enu.east);
        assert_vec3_bits(enu.north, exp_enu.north);
        assert_vec3_bits(enu.up, exp_enu.up);

        // SPK, SPK kernels, and BarycentricState observations at ET 755_000_000.5.
        let et = 755_000_000.5;
        let mut pck440: *mut SidereonBinaryPck = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_binary_pck_from_bytes(
                    MOON_PA_440_BPC.as_ptr(),
                    MOON_PA_440_BPC.len(),
                    &mut pck440,
                )
            },
            SidereonStatus::Ok
        );
        let mut me_orient: *mut SidereonBodyOrientation = ptr::null_mut();
        assert_eq!(
            unsafe {
                sidereon_moon_me_orientation_from_pck(
                    pck440,
                    SidereonMoonFrameSeries::De440 as u32,
                    et,
                    &mut me_orient,
                )
            },
            SidereonStatus::Ok
        );
        let core_pck440 = bf::BinaryPck::from_bytes(MOON_PA_440_BPC).unwrap();
        let core_me_orient =
            bf::moon_me_orientation_from_pck(&core_pck440, bf::MoonFrameSeries::De440, et).unwrap();

        let mut spk: *mut SidereonSpk = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_spk_load(DE440S_BSP.as_ptr(), DE440S_BSP.len(), &mut spk) },
            SidereonStatus::Ok
        );
        let core_spk = Spk::from_bytes(DE440S_BSP).unwrap();

        // Check all option combinations (default, geometric, astrometric, partial switches).
        let option_cases = [
            (
                sidereon_body_observe_options_v1_default(),
                bf::BodyObserveOptions::default(),
            ),
            (
                sidereon_body_observe_options_v1_geometric(),
                bf::BodyObserveOptions::geometric(),
            ),
            (
                sidereon_body_observe_options_v1_astrometric(),
                bf::BodyObserveOptions::astrometric(),
            ),
            (
                SidereonBodyObserveOptionsV1 {
                    abi_version: SIDEREON_BODY_OBSERVE_OPTIONS_V1_ABI,
                    light_time: true,
                    deflection: false,
                    aberration: true,
                },
                bf::BodyObserveOptions::default().with_deflection(false),
            ),
        ];
        for (c_opts, core_opts) in option_cases {
            let mut obs_spk = SidereonBodySurfaceObservation::default();
            assert_eq!(
                unsafe {
                    sidereon_observe_from_body_surface_spk(
                        &observer,
                        me_orient,
                        spk,
                        399,
                        &c_opts,
                        &mut obs_spk,
                    )
                },
                SidereonStatus::Ok
            );
            let exp_spk = bf::observe_from_body_surface(
                &core_observer,
                &core_me_orient,
                bf::BodyTarget::Spk {
                    kernel: &core_spk,
                    naif_id: 399,
                },
                core_opts,
            )
            .unwrap();
            assert_eq!(
                obs_spk.look_angle.azimuth_deg.to_bits(),
                exp_spk.look_angle.azimuth_deg.to_bits()
            );
            assert_eq!(
                obs_spk.look_angle.elevation_deg.to_bits(),
                exp_spk.look_angle.elevation_deg.to_bits()
            );
            assert_eq!(
                obs_spk.look_angle.range_km.to_bits(),
                exp_spk.look_angle.range_km.to_bits()
            );
            assert_eq!(
                obs_spk.light_time_s.to_bits(),
                exp_spk.light_time_s.to_bits()
            );
            assert_vec3_bits(obs_spk.astrometric_icrf_km, exp_spk.astrometric_icrf_km);
            assert_vec3_bits(obs_spk.apparent_icrf_km, exp_spk.apparent_icrf_km);
            assert_vec3_bits(
                obs_spk.apparent_body_fixed_km,
                exp_spk.apparent_body_fixed_km,
            );

            // Multi-kernel SPK path matches bit for bit.
            let kernel_list: [*const SidereonSpk; 1] = [spk];
            let mut obs_stack = SidereonBodySurfaceObservation::default();
            assert_eq!(
                unsafe {
                    sidereon_observe_from_body_surface_spk_kernels(
                        &observer,
                        me_orient,
                        kernel_list.as_ptr(),
                        kernel_list.len(),
                        399,
                        &c_opts,
                        &mut obs_stack,
                    )
                },
                SidereonStatus::Ok
            );
            assert_eq!(
                obs_stack.light_time_s.to_bits(),
                exp_spk.light_time_s.to_bits()
            );
            assert_vec3_bits(
                obs_stack.apparent_body_fixed_km,
                exp_spk.apparent_body_fixed_km,
            );
        }

        // BarycentricState path.
        let earth_ssb = core_spk.spk_state_in_frame(399, 0, et, 1).unwrap();
        let mut obs_bary = SidereonBodySurfaceObservation::default();
        assert_eq!(
            unsafe {
                sidereon_observe_from_body_surface_barycentric_state(
                    &observer,
                    me_orient,
                    spk,
                    earth_ssb.position_km.as_ptr(),
                    earth_ssb.velocity_km_s.as_ptr(),
                    ptr::null(),
                    &mut obs_bary,
                )
            },
            SidereonStatus::Ok
        );
        let exp_bary = bf::observe_from_body_surface(
            &core_observer,
            &core_me_orient,
            bf::BodyTarget::BarycentricState {
                kernel: &core_spk,
                position_km: earth_ssb.position_km,
                velocity_km_s: earth_ssb.velocity_km_s,
            },
            bf::BodyObserveOptions::default(),
        )
        .unwrap();
        assert_eq!(
            obs_bary.light_time_s.to_bits(),
            exp_bary.light_time_s.to_bits()
        );
        assert_vec3_bits(obs_bary.apparent_icrf_km, exp_bary.apparent_icrf_km);

        // DirectBarycentricStates path (both with Sun and without Sun).
        let moon_ssb = core_spk.spk_state_in_frame(301, 0, et, 1).unwrap();
        let sun_ssb = core_spk.spk_state_in_frame(10, 0, et, 1).unwrap();
        let mut obs_direct = SidereonBodySurfaceObservation::default();
        assert_eq!(
            unsafe {
                sidereon_observe_from_body_surface_direct(
                    &observer,
                    me_orient,
                    moon_ssb.position_km.as_ptr(),
                    moon_ssb.velocity_km_s.as_ptr(),
                    earth_ssb.position_km.as_ptr(),
                    earth_ssb.velocity_km_s.as_ptr(),
                    sun_ssb.position_km.as_ptr(),
                    ptr::null(),
                    &mut obs_direct,
                )
            },
            SidereonStatus::Ok
        );
        let exp_direct = bf::observe_from_body_surface(
            &core_observer,
            &core_me_orient,
            bf::BodyTarget::DirectBarycentricStates {
                observer_body_position_km: moon_ssb.position_km,
                observer_body_velocity_km_s: moon_ssb.velocity_km_s,
                target_position_km: earth_ssb.position_km,
                target_velocity_km_s: earth_ssb.velocity_km_s,
                sun_position_km: Some(sun_ssb.position_km),
            },
            bf::BodyObserveOptions::default(),
        )
        .unwrap();
        assert_eq!(
            obs_direct.light_time_s.to_bits(),
            exp_direct.light_time_s.to_bits()
        );
        assert_vec3_bits(obs_direct.apparent_icrf_km, exp_direct.apparent_icrf_km);

        // Speed limit refusal: |v| >= c / 2 returns ObserverSpeedExceedsLimit.
        let fast_vel = [150_000.0, 0.0, 0.0];
        assert_eq!(
            unsafe {
                sidereon_observe_from_body_surface_direct(
                    &observer,
                    me_orient,
                    moon_ssb.position_km.as_ptr(),
                    fast_vel.as_ptr(),
                    earth_ssb.position_km.as_ptr(),
                    earth_ssb.velocity_km_s.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    &mut obs_direct,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (fam, payload) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::BodyObserve);
        assert_eq!(payload["error"]["kind"], "observer_speed_exceeds_limit");
        let core_speed_err = bf::observe_from_body_surface(
            &core_observer,
            &core_me_orient,
            bf::BodyTarget::DirectBarycentricStates {
                observer_body_position_km: moon_ssb.position_km,
                observer_body_velocity_km_s: fast_vel,
                target_position_km: earth_ssb.position_km,
                target_velocity_km_s: earth_ssb.velocity_km_s,
                sun_position_km: None,
            },
            bf::BodyObserveOptions::default(),
        )
        .unwrap_err();
        let bf::BodyObserveError::ObserverSpeedExceedsLimit {
            speed_km_s,
            limit_km_s,
        } = core_speed_err
        else {
            panic!("expected ObserverSpeedExceedsLimit");
        };
        assert_eq!(
            payload["error"]["fields"]["speed_km_s"],
            engine_f64(speed_km_s)
        );
        assert_eq!(
            payload["error"]["fields"]["limit_km_s"],
            engine_f64(limit_km_s)
        );

        // Frame mismatch between observer (MoonMe) and orientation (IAU Mars).
        let mut mars_orient: *mut SidereonBodyOrientation = ptr::null_mut();
        assert_eq!(
            unsafe { sidereon_iau_orientation(SidereonIauBody::Mars as u32, et, &mut mars_orient) },
            SidereonStatus::Ok
        );
        assert_eq!(
            unsafe {
                sidereon_observe_from_body_surface_direct(
                    &observer,
                    mars_orient,
                    moon_ssb.position_km.as_ptr(),
                    moon_ssb.velocity_km_s.as_ptr(),
                    earth_ssb.position_km.as_ptr(),
                    earth_ssb.velocity_km_s.as_ptr(),
                    ptr::null(),
                    ptr::null(),
                    &mut obs_direct,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (fam, payload) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::BodyObserve);
        assert_eq!(payload["error"]["kind"], "body_frame");
        assert_eq!(
            payload["error"]["fields"]["cause"]["kind"],
            "frame_mismatch"
        );

        // Early validation failure clears prior retained engine error.
        let bad_opts = SidereonBodyObserveOptionsV1 {
            abi_version: 99,
            light_time: true,
            deflection: true,
            aberration: true,
        };
        assert_eq!(
            unsafe {
                sidereon_observe_from_body_surface_direct(
                    &observer,
                    me_orient,
                    moon_ssb.position_km.as_ptr(),
                    moon_ssb.velocity_km_s.as_ptr(),
                    earth_ssb.position_km.as_ptr(),
                    earth_ssb.velocity_km_s.as_ptr(),
                    ptr::null(),
                    &bad_opts,
                    &mut obs_direct,
                )
            },
            SidereonStatus::InvalidArgument
        );
        let (fam, _) = read_last_engine_error();
        assert_eq!(fam, SidereonEngineErrorFamily::None);

        unsafe {
            sidereon_body_orientation_free(mars_orient);
            sidereon_body_orientation_free(me_orient);
            sidereon_binary_pck_free(pck440);
            sidereon_spk_free(spk);
        }
    }

    #[test]
    fn table_driven_body_frames_error_mappers_and_input_validation() {
        clear_engine_error();

        let bf_cases = [
            (
                bf::BodyFrameError::InvalidInput {
                    field: "et_tdb_s",
                    reason: "must be finite",
                },
                "invalid_input",
            ),
            (
                bf::BodyFrameError::UnknownBody { naif_id: 999 },
                "unknown_body",
            ),
            (
                bf::BodyFrameError::FrameMismatch {
                    expected: bf::IauBody::Mars.frame(),
                    actual: bf::MoonFrameSeries::De440.me_frame(),
                },
                "frame_mismatch",
            ),
            (
                bf::BodyFrameError::CenterMismatch {
                    expected: 499,
                    actual: 301,
                },
                "center_mismatch",
            ),
            (
                bf::BodyFrameError::DegenerateGeometry { reason: "origin" },
                "degenerate_geometry",
            ),
            (bf::BodyFrameError::NonFinite, "non_finite"),
        ];
        for (err, expected_kind) in bf_cases {
            let v = body_frame_error_value(&err);
            assert_eq!(v["kind"], expected_kind);
        }

        let pck_cases = [
            (
                bf::PckError::Io {
                    path: "a.bpc".into(),
                    message: "missing".into(),
                },
                "io",
            ),
            (
                bf::PckError::Truncated {
                    context: "header",
                    needed: 1024,
                    actual: 8,
                },
                "truncated",
            ),
            (
                bf::PckError::UnsupportedDafId {
                    id_word: "DAF/SPK".into(),
                },
                "unsupported_daf_id",
            ),
            (
                bf::PckError::UnsupportedBinaryFormat {
                    binary_format: "VAX-GFLT".into(),
                },
                "unsupported_binary_format",
            ),
            (
                bf::PckError::UnsupportedSummaryShape { nd: 2, ni: 6 },
                "unsupported_summary_shape",
            ),
            (
                bf::PckError::InvalidField {
                    field: "fward",
                    value: -1,
                },
                "invalid_field",
            ),
            (
                bf::PckError::InvalidDoubleField {
                    field: "et",
                    value: f64::NAN,
                },
                "invalid_double_field",
            ),
            (
                bf::PckError::UnknownFrame { frame_id: 31999 },
                "unknown_frame",
            ),
            (
                bf::PckError::OutOfCoverage {
                    et: 0.0,
                    start_et: 10.0,
                    stop_et: 20.0,
                },
                "out_of_coverage",
            ),
            (
                bf::PckError::CoverageGap {
                    frame_id: 31008,
                    et: 50.0,
                },
                "coverage_gap",
            ),
            (
                bf::PckError::UnsupportedSegmentType { data_type: 99 },
                "unsupported_segment_type",
            ),
            (
                bf::PckError::InvalidSegmentLayout { context: "rsize" },
                "invalid_segment_layout",
            ),
            (
                bf::PckError::NonInertialFrameRotation { from: 999, to: 1 },
                "non_inertial_frame_rotation",
            ),
            (bf::PckError::NonFinite, "non_finite"),
        ];
        for (err, expected_kind) in pck_cases {
            let v = pck_error_value(&err);
            assert_eq!(v["kind"], expected_kind);
        }

        let obs_cases = [
            (
                bf::BodyObserveError::BodyFrame(bf::BodyFrameError::NonFinite),
                "body_frame",
            ),
            (
                bf::BodyObserveError::Spk(sidereon_core::astro::spk::SpkError::UnknownBody {
                    body: 123,
                }),
                "spk",
            ),
            (
                bf::BodyObserveError::ObserverSpeedExceedsLimit {
                    speed_km_s: 150_000.0,
                    limit_km_s: 149_896.229,
                },
                "observer_speed_exceeds_limit",
            ),
            (bf::BodyObserveError::NonFinite, "non_finite"),
            (
                bf::BodyObserveError::DegenerateGeometry,
                "degenerate_geometry",
            ),
        ];
        for (err, expected_kind) in obs_cases {
            let v = body_observe_error_value(&err);
            assert_eq!(v["kind"], expected_kind);
        }

        // Inactive non-zero fields and mismatched body_id on SidereonBodyFixedFrame are rejected.
        let bad_frame = SidereonBodyFixedFrame {
            kind: SidereonBodyFixedFrameKind::Iau as u32,
            iau_body: SidereonIauBody::Mars as u32,
            moon_series: 1,
            pck_frame_id: 0,
            body_id: 499,
        };
        let mut center = 0;
        assert_eq!(
            unsafe { sidereon_body_fixed_frame_center_body_id(&bad_frame, &mut center) },
            SidereonStatus::InvalidArgument
        );
        let mismatch_body_frame = SidereonBodyFixedFrame {
            kind: SidereonBodyFixedFrameKind::Iau as u32,
            iau_body: SidereonIauBody::Mars as u32,
            moon_series: 0,
            pck_frame_id: 0,
            body_id: 301,
        };
        assert_eq!(
            unsafe { sidereon_body_fixed_frame_center_body_id(&mismatch_body_frame, &mut center) },
            SidereonStatus::InvalidArgument
        );
    }
}
