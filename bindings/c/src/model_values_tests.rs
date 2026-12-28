//! Values of the atmosphere, the ellipsoid, the geoid, fences, almanacs, repeating
//! residuals and signals of several parts.

use super::*;
use crate::geodesic::*;
use crate::geofence::*;
use crate::geoid::*;
use crate::gnss_almanac::*;
use crate::ionex::*;
use crate::rinex_clock::{instant_to_clock_epoch, SidereonClockEpoch};
use crate::sidereal::*;
use crate::signal::*;
use crate::source_positioning_tests::last_message;
use std::mem::MaybeUninit;

const INVALID: SidereonStatus = SidereonStatus::InvalidArgument;

fn ok(status: SidereonStatus) {
    assert_eq!(status, SidereonStatus::Ok, "{}", last_message());
}

fn filled<T>(call: impl FnOnce(*mut T) -> SidereonStatus) -> T {
    let mut out = MaybeUninit::<T>::zeroed();
    ok(call(out.as_mut_ptr()));
    unsafe { out.assume_init() }
}

fn list<T>(call: impl Fn(*mut T, usize, *mut usize, *mut usize) -> SidereonStatus) -> Vec<T> {
    let (mut written, mut required) = (9, 9);
    ok(call(ptr::null_mut(), 0, &mut written, &mut required));
    let mut rows = Vec::with_capacity(required);
    ok(call(
        rows.as_mut_ptr(),
        required,
        &mut written,
        &mut required,
    ));
    unsafe { rows.set_len(written) };
    assert_eq!(written, required);
    rows
}

/// The first case of the test driver of the model.
fn first_case() -> SidereonAtmosphereInput {
    SidereonAtmosphereInput {
        year: 0,
        doy: 172,
        sec: 29_000.0,
        alt_km: 400.0,
        lat_deg: 60.0,
        lon_deg: -70.0,
        has_lst: true,
        lst: 16.0,
        f107: 150.0,
        f107a: 150.0,
        ap: 4.0,
        ..sidereon_atmosphere_input_default()
    }
}

fn detailed(
    input: &SidereonAtmosphereInput,
    options: *const SidereonAtmosphereOptions,
) -> SidereonAtmosphereComposition {
    filled(|out| unsafe { sidereon_atmosphere_nrlmsise00_detailed(input, options, out) })
}

#[test]
fn the_composition_of_the_atmosphere_is_the_published_one() {
    let input = first_case();
    let mut options: SidereonAtmosphereOptions =
        filled(|out| unsafe { sidereon_atmosphere_options_init(out) });
    options.switches[0] = 0;
    options.anomalous_oxygen_in_total = false;
    let found = detailed(&input, &options);
    // Densities per cubic centimetre, to the digits of the table.
    let expected = [
        (found.helium, 6.665_177e5),
        (found.oxygen, 1.138_806e8),
        (found.nitrogen_molecules, 1.998_211e7),
        (found.oxygen_molecules, 4.022_764e5),
        (found.argon, 3.557_465e3),
        (found.mass_density, 4.074_714e-15),
        (found.hydrogen, 3.475_312e4),
        (found.nitrogen, 4.095_913e6),
        (found.anomalous_oxygen, 2.667_273e4),
        (found.exospheric_temperature_k, 1.250_540e3),
        (found.temperature_k, 1.241_416e3),
    ];
    for (found, expected) in expected {
        assert!(
            (found / expected - 1.0).abs() < 1.0e-6,
            "{found} {expected}"
        );
    }
}

#[test]
fn default_options_give_the_plain_density() {
    let mut input = first_case();
    let options: SidereonAtmosphereOptions =
        filled(|out| unsafe { sidereon_atmosphere_options_init(out) });
    for history in [false, true] {
        input.has_ap_array = history;
        input.ap_array = [100.0; SIDEREON_ATMOSPHERE_AP_ARRAY_LEN];
        let plain: SidereonAtmosphereOutput =
            filled(|out| unsafe { sidereon_atmosphere_nrlmsise00(&input, out) });
        let mut stated = options;
        if history {
            stated.switches[9] = -1;
        }
        for options in [ptr::null(), ptr::from_ref(&stated)] {
            let found = detailed(&input, options);
            assert_eq!(found.mass_density, plain.density_kg_m3);
            assert_eq!(found.temperature_k, plain.temperature_k);
        }
    }
    let mut out = MaybeUninit::uninit();
    let mut status = |input: &SidereonAtmosphereInput, options: &SidereonAtmosphereOptions| unsafe {
        sidereon_atmosphere_nrlmsise00_detailed(input, options, out.as_mut_ptr())
    };
    // The history is not read with this switch at 1, and is missing with it at -1.
    assert_eq!(status(&input, &options), INVALID);
    input.has_ap_array = false;
    let mut changed = options;
    changed.switches[9] = -1;
    assert_eq!(status(&input, &changed), INVALID);
    for (index, value) in [(0, 2), (0, -1), (1, 3), (8, -1), (23, 5)] {
        let mut changed = options;
        changed.switches[index] = value;
        assert_eq!(status(&input, &changed), INVALID, "{index}");
    }
    input.alt_km = -1.0;
    assert_eq!(status(&input, &options), INVALID);
}

#[test]
fn the_local_solar_time_comes_from_the_longitude() {
    let mut hours = 9.0;
    unsafe {
        ok(sidereon_atmosphere_local_solar_time(
            36_000.0, 30.0, &mut hours,
        ));
        assert_eq!(hours, 12.0);
        ok(sidereon_atmosphere_local_solar_time(0.0, -15.0, &mut hours));
        assert_eq!(
            hours,
            sidereon_core::astro::atmosphere::local_solar_time(0.0, -15.0)
        );
        assert_eq!(
            sidereon_atmosphere_local_solar_time(f64::NAN, 0.0, &mut hours),
            INVALID
        );
        assert_eq!(hours, 0.0);
    }
}

#[test]
fn an_ellipsoid_has_its_radii_and_area() {
    unsafe {
        let wgs84: SidereonGeodesicEllipsoidProperties =
            filled(|out| sidereon_geodesic_ellipsoid_properties(ptr::null(), out));
        assert_eq!(wgs84.equatorial_radius_m, 6_378_137.0);
        assert!((wgs84.polar_radius_m - 6_356_752.314_245).abs() < 1.0e-6);
        assert!((1.0 / wgs84.flattening - 298.257_223_563).abs() < 1.0e-9);
        assert!((wgs84.total_area_m2 - 510_065_621_724_088.44).abs() < 1.0);

        let grs80 = filled(|out| sidereon_geodesic_ellipsoid_grs80(out));
        let shape: SidereonGeodesicEllipsoidProperties =
            filled(|out| sidereon_geodesic_ellipsoid_properties(grs80, out));
        assert!((1.0 / shape.flattening - 298.257_222_101).abs() < 1.0e-8);
        sidereon_geodesic_ellipsoid_free(grs80);

        let sphere = filled(|out| sidereon_geodesic_ellipsoid_new(2.0, 0.0, out));
        let shape: SidereonGeodesicEllipsoidProperties =
            filled(|out| sidereon_geodesic_ellipsoid_properties(sphere, out));
        assert_eq!(shape.polar_radius_m, 2.0);
        assert!((shape.total_area_m2 / (16.0 * std::f64::consts::PI) - 1.0).abs() < 1.0e-15);
        sidereon_geodesic_ellipsoid_free(sphere);
    }
}

fn at(lat_deg: f64, lon_deg: f64) -> SidereonGeodetic {
    SidereonGeodetic {
        lat_rad: lat_deg.to_radians(),
        lon_rad: lon_deg.to_radians(),
        height_m: 0.0,
    }
}

fn fence(vertices: &[SidereonGeodetic]) -> *mut SidereonGeofence {
    let mut error = SidereonGeofenceErrorKind::None;
    filled(|out| unsafe {
        sidereon_geofence_create(vertices.as_ptr(), vertices.len(), &mut error, out)
    })
}

#[test]
fn a_fence_lists_its_vertices_and_the_crossings_of_a_track() {
    let corners = [at(0.0, 0.0), at(0.0, 0.01), at(0.01, 0.01), at(0.01, 0.0)];
    let square = fence(&corners);
    unsafe {
        let edges: usize = filled(|out| sidereon_geofence_edge_count(square, out));
        assert_eq!(edges, 4);
        let found = list(|out, len, written, required| {
            sidereon_geofence_vertices(square, out, len, written, required)
        });
        let radians = |rows: &[SidereonGeodetic]| {
            rows.iter()
                .map(|row| (row.lat_rad, row.lon_rad))
                .collect::<Vec<_>>()
        };
        assert_eq!(radians(&found), radians(&corners));

        let track = [
            at(0.005, -0.005),
            at(0.005, 0.002),
            at(0.005, 0.008),
            at(0.005, 0.015),
            at(0.005, 0.004),
        ];
        let events = list(|out, len, written, required| {
            let mut error = SidereonGeofenceErrorKind::Dop;
            let status = sidereon_geofence_crossings(
                square,
                track.as_ptr(),
                track.len(),
                &mut error,
                out,
                len,
                written,
                required,
            );
            assert!(matches!(error, SidereonGeofenceErrorKind::None));
            status
        });
        let events: Vec<_> = events
            .iter()
            .map(|event| (event.sample_index, event.kind, event.inside_probability))
            .collect();
        let entered = SidereonGeofenceCrossingKind::Entered as u32;
        let left = SidereonGeofenceCrossingKind::Left as u32;
        assert_eq!(
            events,
            [(1, entered, 1.0), (3, left, 0.0), (4, entered, 1.0)]
        );

        let mut error = SidereonGeofenceErrorKind::None;
        let (mut written, mut required) = (0, 0);
        let bad = [at(0.0, 0.0), at(f64::NAN, 0.0)];
        assert_eq!(
            sidereon_geofence_crossings(
                square,
                bad.as_ptr(),
                2,
                &mut error,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required
            ),
            INVALID
        );
        assert!(matches!(error, SidereonGeofenceErrorKind::InvalidInput));
        sidereon_geofence_free(square);
    }
}

#[test]
fn the_planar_distance_is_given_for_small_fences() {
    let small = fence(&[at(0.0, 0.0), at(0.0, 0.01), at(0.01, 0.01), at(0.01, 0.0)]);
    let large = fence(&[at(0.0, 0.0), at(0.0, 40.0), at(40.0, 40.0), at(40.0, 0.0)]);
    unsafe {
        for (fence, position, expected) in [
            (small, at(0.005, 0.005), true),
            (small, at(0.02, 0.005), true),
            (small, at(50.0, 0.0), false),
            (large, at(20.0, 20.0), false),
        ] {
            let applies: bool =
                filled(|out| sidereon_geofence_planar_fast_path_applies(fence, position, out));
            assert_eq!(applies, expected);
            let mut error = SidereonGeofenceErrorKind::Dop;
            let (mut present, mut planar, mut geodesic) = (!expected, 9.0, 0.0);
            ok(sidereon_geofence_distance_planar_fast(
                fence,
                position,
                &mut error,
                &mut present,
                &mut planar,
            ));
            assert!(matches!(error, SidereonGeofenceErrorKind::None));
            assert_eq!(present, expected);
            if !expected {
                assert_eq!(planar, 0.0);
                continue;
            }
            ok(sidereon_geofence_distance_to_boundary(
                fence,
                position,
                &mut error,
                &mut geodesic,
            ));
            assert!((planar - geodesic).abs() < 1.0e-3, "{planar} {geodesic}");
        }
        sidereon_geofence_free(small);
        sidereon_geofence_free(large);
    }
}

#[test]
fn a_geoid_grid_shows_its_extent_and_samples() {
    unsafe {
        let values = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let grid = filled(|out| {
            sidereon_geoid_grid_new(40.0, -10.0, 0.5, 0.25, 2, 3, values.as_ptr(), 6, out)
        });
        let info: SidereonGeoidGridInfo = filled(|out| sidereon_geoid_grid_info(grid, out));
        assert_eq!(
            info,
            SidereonGeoidGridInfo {
                n_lat: 2,
                n_lon: 3,
                dlat_deg: 0.5,
                dlon_deg: 0.25,
                lat_min_deg: 40.0,
                lon_min_deg: -10.0,
                node_lat_min_deg: 40.0,
                node_lon_min_deg: -10.0,
                node_lat_max_deg: 40.5,
                node_lon_max_deg: -9.5,
                registration: 0,
                nodata_count: 0,
            }
        );
        let (mut present, mut sample) = (false, 0.0);
        for (index, &value) in values.iter().enumerate() {
            ok(sidereon_geoid_grid_sample(
                grid,
                index / 3,
                index % 3,
                &mut present,
                &mut sample,
            ));
            assert_eq!((present, sample), (true, value));
        }
        for (row, column) in [(2, 0), (0, 3)] {
            assert_eq!(
                sidereon_geoid_grid_sample(grid, row, column, &mut present, &mut sample),
                INVALID
            );
            assert_eq!((present, sample), (false, 0.0));
        }
        sidereon_geoid_grid_free(grid);
    }
}

#[test]
fn a_sample_without_a_value_is_marked() {
    let bytes = include_bytes!("../tests/fixtures/geoid/nrcan_ht2_nodata_window.gtx");
    let grid = SidereonGeoidGrid {
        inner: GeoidGrid::from_proj_gtx(bytes).unwrap(),
    };
    let info: SidereonGeoidGridInfo = filled(|out| unsafe { sidereon_geoid_grid_info(&grid, out) });
    assert!(info.nodata_count > 0);
    let mut missing = 0;
    for row in 0..info.n_lat {
        for column in 0..info.n_lon {
            let (mut present, mut sample) = (true, 1.0);
            ok(unsafe {
                sidereon_geoid_grid_sample(&grid, row, column, &mut present, &mut sample)
            });
            if !present {
                assert_eq!(sample, 0.0);
                missing += 1;
            }
        }
    }
    assert_eq!(missing, info.nodata_count);
}

#[test]
fn heights_of_the_coarse_geoid_differ_by_its_undulation() {
    let (lat, lon) = (0.8, 0.2);
    let (mut undulation, mut height) = (0.0, 0.0);
    unsafe {
        ok(sidereon_coarse_geoid_undulation(lat, lon, &mut undulation));
        assert_ne!(undulation, 0.0);
        ok(sidereon_coarse_orthometric_height_m(
            100.0,
            lat,
            lon,
            &mut height,
        ));
        assert_eq!(height, 100.0 - undulation);
        ok(sidereon_coarse_ellipsoidal_height_m(
            100.0,
            lat,
            lon,
            &mut height,
        ));
        assert_eq!(height, 100.0 + undulation);
        for call in [
            sidereon_coarse_orthometric_height_m,
            sidereon_coarse_ellipsoidal_height_m,
        ] {
            assert_eq!(call(f64::NAN, lat, lon, &mut height), INVALID);
            assert_eq!(call(100.0, f64::NAN, lon, &mut height), INVALID);
        }
    }
}

#[test]
fn an_almanac_record_has_a_health_and_a_reference_time() {
    let bytes = include_bytes!("../tests/fixtures/gnss_almanac/navcen_2026_w402.al3");
    unsafe {
        let almanac = filled(|out| {
            sidereon_gnss_almanac_parse(bytes.as_ptr(), bytes.len(), 0, 2450, ptr::null(), out)
        });
        let mut record = list(|out, len, written, required| {
            sidereon_gnss_almanac_records(almanac, out, len, written, required)
        })[0];
        sidereon_gnss_almanac_free(almanac);
        let health = |record: &SidereonGnssAlmanacRecord| -> SidereonAlmanacHealth {
            filled(|out| sidereon_gnss_almanac_record_health(record, out))
        };
        record.health = 0;
        let good = health(&record);
        assert_eq!(good.status, SidereonAlmanacHealthStatus::Healthy as u32);
        assert!(good.all_signals_healthy && good.has_gps && !good.has_qzss);
        record.health = 0b1010_0011;
        let bad = health(&record);
        assert_eq!(bad.status, SidereonAlmanacHealthStatus::Unhealthy as u32);
        assert_eq!((bad.gps_nav_data_health, bad.gps_signal_health), (5, 3));
        assert!(!bad.gps_satellite_absent && !bad.all_signals_healthy);
        record.health = 0x3F;
        assert!(health(&record).gps_satellite_absent);

        let toa: SidereonClockEpoch = filled(|out| sidereon_gnss_almanac_record_toa(&record, out));
        let mut engine = sidereon_core::gnss_almanac::AlmanacRecord::new(
            GnssSatelliteId::new(GnssSystem::Gps, record.satellite_prn).unwrap(),
            record.week,
            record.toa_s,
        )
        .unwrap();
        let expected = instant_to_clock_epoch(&engine.toa_instant().unwrap());
        assert_eq!(
            (toa.scale, toa.representation, toa.nanos_high, toa.nanos_low),
            (
                expected.scale,
                expected.representation,
                expected.nanos_high,
                expected.nanos_low
            )
        );
        engine.week += 1;
        let later = instant_to_clock_epoch(&engine.toa_instant().unwrap());
        assert_eq!(later.nanos_low - toa.nanos_low, 604_800_000_000_000);

        record.system = SidereonGnssSystem::Qzss as u32;
        record.satellite_prn = 1;
        record.file_prn = 193;
        record.health = 0b0_0001;
        let part = health(&record);
        assert_eq!(
            part.status,
            SidereonAlmanacHealthStatus::PartiallyHealthy as u32
        );
        assert!(part.has_qzss && !part.has_gps);
        assert!(part.qzss_l1ca_healthy && part.qzss_l1c_healthy && !part.qzss_l1cb_healthy);
        record.system = 99;
        let mut out = MaybeUninit::uninit();
        assert_eq!(
            sidereon_gnss_almanac_record_health(&record, out.as_mut_ptr()),
            INVALID
        );
    }
}

#[test]
fn the_ionisation_level_follows_the_coefficients() {
    let level = |ai0, ai1, ai2, mu| {
        let mut out = 9.0;
        let status =
            unsafe { sidereon_galileo_effective_ionisation_level(ai0, ai1, ai2, mu, &mut out) };
        (status, out)
    };
    assert_eq!(level(0.0, 0.0, 0.0, 30.0), (SidereonStatus::Ok, 63.7));
    assert_eq!(level(100.0, 0.5, 0.25, 2.0), (SidereonStatus::Ok, 102.0));
    assert_eq!(level(900.0, 0.0, 0.0, 2.0), (SidereonStatus::Ok, 400.0));
    assert_eq!(level(-5.0, 0.0, 0.0, 2.0), (SidereonStatus::Ok, 0.0));
    assert_eq!(level(f64::NAN, 0.0, 0.0, 2.0), (INVALID, 0.0));
    assert_eq!(level(1.0, 0.0, 0.0, f64::INFINITY), (INVALID, 0.0));
}

#[test]
fn a_period_is_scored_at_the_interval_of_the_samples() {
    // A period of 120 s in samples 30 s apart.
    let series: Vec<f64> = (0..200)
        .map(|index| [1.0, 3.0, -2.0, 0.5][index % 4] + 1.0e-3 * f64::from(index as u32 % 7))
        .collect();
    let periods = [120.0, 90.0];
    let scores = |interval_s| {
        list(|out, len, written, required| unsafe {
            sidereon_sidereal_periodicity_strength_with_sample_interval(
                series.as_ptr(),
                series.len(),
                periods.as_ptr(),
                periods.len(),
                interval_s,
                out,
                len,
                written,
                required,
            )
        })
        .iter()
        .map(|row: &SidereonSiderealPeriodicityStrength| (row.period_s, row.strength))
        .collect::<Vec<_>>()
    };
    let found = scores(30.0);
    assert_eq!(found[0].0, 120.0);
    assert!(found[0].1 > 0.9 && found[1].1 < 0.5, "{found:?}");
    let plain: Vec<_> = list(|out, len, written, required| unsafe {
        sidereon_sidereal_periodicity_strength(
            series.as_ptr(),
            series.len(),
            periods.as_ptr(),
            periods.len(),
            out,
            len,
            written,
            required,
        )
    })
    .iter()
    .map(|row| (row.period_s, row.strength))
    .collect();
    assert_eq!(scores(1.0), plain);
    let (mut written, mut required) = (0, 0);
    for interval_s in [0.0, -1.0, f64::NAN] {
        let status = unsafe {
            sidereon_sidereal_periodicity_strength_with_sample_interval(
                series.as_ptr(),
                series.len(),
                periods.as_ptr(),
                periods.len(),
                interval_s,
                ptr::null_mut(),
                0,
                &mut written,
                &mut required,
            )
        };
        assert_eq!(status, INVALID);
    }
}

#[test]
fn a_signal_of_several_parts_is_the_sum_of_them() {
    let boc = |m, n| SidereonSignalAnalysisModulation {
        kind: SidereonSignalAnalysisModulationKind::BocSine as u32,
        order: 0.0,
        m,
        n,
    };
    let part = |weight, modulation| SidereonSignalWeightedComponent { weight, modulation };
    let mboc = [
        part(10.0 / 11.0, boc(1.0, 1.0)),
        part(1.0 / 11.0, boc(6.0, 1.0)),
    ];
    let known = SidereonSignalAnalysisModulation {
        kind: SidereonSignalAnalysisModulationKind::Mboc611Over11 as u32,
        order: 0.0,
        m: 0.0,
        n: 0.0,
    };
    unsafe {
        for offset_hz in [0.0, 1.0e6, -6.1e6] {
            let own: f64 =
                filled(|out| sidereon_signal_weighted_psd_hz(mboc.as_ptr(), 2, offset_hz, out));
            let expected: f64 = filled(|out| sidereon_signal_psd_hz(&known, offset_hz, out));
            assert!((own - expected).abs() <= 1.0e-15 * expected.abs().max(1.0e-9));
        }
        let rate: f64 = filled(|out| sidereon_signal_weighted_code_rate_hz(mboc.as_ptr(), 2, out));
        assert_eq!(rate, 1.023e6);
        let correlation = |parts: &[SidereonSignalWeightedComponent], delay_s| -> f64 {
            filled(|out| {
                sidereon_signal_weighted_autocorrelation(
                    parts.as_ptr(),
                    parts.len(),
                    delay_s,
                    24.0e6,
                    out,
                )
            })
        };
        assert!((correlation(&mboc, 0.0) - 1.0).abs() < 1.0e-9);
        let one = [part(1.0, boc(1.0, 1.0))];
        // The first side peak of BOC(1,1) is half a chip away and near -1/2.
        let side = correlation(&one, 0.5 / 1.023e6);
        assert!((side + 0.5).abs() < 0.05, "{side}");

        let mut out = 9.0;
        let mixed = [part(0.5, boc(1.0, 1.0)), part(0.5, boc(10.0, 5.0))];
        assert_ne!(
            sidereon_signal_weighted_code_rate_hz(mixed.as_ptr(), 2, &mut out),
            SidereonStatus::Ok
        );
        for parts in [
            &[][..],
            &[part(0.5, boc(1.0, 1.0))],
            &[part(-1.0, boc(1.0, 1.0)), part(2.0, boc(1.0, 1.0))],
        ] {
            let status =
                sidereon_signal_weighted_psd_hz(parts.as_ptr(), parts.len(), 0.0, &mut out);
            assert_ne!(status, SidereonStatus::Ok);
            assert_eq!(out, 0.0);
        }
    }
}
