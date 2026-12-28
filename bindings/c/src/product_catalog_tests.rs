//! The product catalog, archive listings, station, terrain and space weather
//! names, and commit records, against the engine.

use std::ffi::{c_char, CStr, CString};
use std::mem::MaybeUninit;
use std::ptr;

use serde_json::{json, Value};
use sidereon_core::data::{self as catalog, AnalysisCenter, ProductDate, ProductDateTime};

use super::*;
use crate::acquisition::SidereonUltraIssue;
use crate::data_distribution::*;
use crate::product_catalog::*;

fn text(value: &str) -> CString {
    CString::new(value).unwrap()
}

unsafe fn bytes(
    read: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> Vec<u8> {
    let (mut written, mut required) = (usize::MAX, usize::MAX);
    assert_eq!(
        read(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::Ok,
        "{}",
        last_error()
    );
    let mut out = vec![0; required];
    assert_eq!(
        read(out.as_mut_ptr(), required, &mut written, &mut required),
        SidereonStatus::Ok
    );
    assert_eq!((written, required), (out.len(), out.len()));
    out
}

unsafe fn object(read: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus) -> Value {
    serde_json::from_slice(&bytes(read)).unwrap()
}

unsafe fn refused(
    read: impl Fn(*mut u8, usize, *mut usize, *mut usize) -> SidereonStatus,
) -> String {
    let (mut written, mut required) = (1, 1);
    assert_eq!(
        read(ptr::null_mut(), 0, &mut written, &mut required),
        SidereonStatus::InvalidArgument
    );
    assert_eq!((written, required), (0, 0));
    last_error()
}

fn last_error() -> String {
    crate::source_positioning_tests::last_message()
}

#[test]
fn the_catalog_lists_every_center_with_its_conventions() {
    unsafe {
        let all = object(|out, len, w, r| sidereon_data_catalog_json(out, len, w, r));
        let centers = all["centers"].as_array().unwrap();
        assert_eq!(centers.len(), catalog::centers().len());
        for (entry, center) in centers.iter().zip(catalog::catalog()) {
            let code = text(center.center.code());
            let one = object(|out, len, w, r| {
                sidereon_data_center_catalog_json(code.as_ptr(), out, len, w, r)
            });
            assert_eq!(&one, entry);
            assert_eq!(entry["host"], center.host);
            assert_eq!(entry["publisher"], center.center.publisher().code());
            assert_eq!(entry["issues"], json!(center.issues));
            assert_eq!(
                entry["products"].as_array().unwrap().len(),
                center.products.len()
            );
            for product in center.products {
                let listed = entry["products"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|row| row["product_type"] == product.product_type.code())
                    .unwrap();
                assert_eq!(
                    listed["default_sample"],
                    catalog::default_sample(center.center, product.product_type).unwrap()
                );
            }
        }
        assert_eq!(all["product_types"].as_array().unwrap().len(), 4);
        for pair in all["no_open_mirrors"].as_array().unwrap() {
            let center = text(pair["center"].as_str().unwrap());
            let product = text(pair["product_type"].as_str().unwrap());
            assert_eq!(
                sidereon_data_open_mirror(center.as_ptr(), product.as_ptr()),
                SidereonStatus::InvalidArgument
            );
        }
        assert_eq!(
            sidereon_data_open_mirror(text("esa").as_ptr(), text("sp3").as_ptr()),
            SidereonStatus::Ok
        );
        let unknown = text("nobody");
        assert!(refused(|out, len, w, r| {
            sidereon_data_center_catalog_json(unknown.as_ptr(), out, len, w, r)
        })
        .contains("nobody"));
    }
}

fn issue(day: u8, time: &str) -> SidereonUltraIssue {
    SidereonUltraIssue {
        year: 2026,
        month: 7,
        day,
        issue: fixed_text("test", "issue", time).unwrap(),
    }
}

#[test]
fn the_issues_and_places_to_try_are_those_of_the_engine() {
    let center = text("igs_ult");
    let target = ProductDateTime::new(ProductDate::new(2026, 7, 12).unwrap(), 13, 5, 0).unwrap();
    unsafe {
        let listed = object(|out, len, w, r| {
            sidereon_data_ultra_issue_candidates_json(
                center.as_ptr(),
                2026,
                7,
                12,
                13,
                5,
                0,
                out,
                len,
                w,
                r,
            )
        });
        let expected = catalog::ultra_issue_candidates(AnalysisCenter::IgsUlt, target).unwrap();
        assert_eq!(listed.as_array().unwrap().len(), expected.len());
        assert_eq!(listed[0], json!({"date": "2026-07-12", "issue": "1200"}));

        let latest = |available: *const SidereonUltraIssue, count| {
            let center = &center;
            move |out, len, w, r| {
                sidereon_data_latest_ultra_sp3_json(
                    center.as_ptr(),
                    2026,
                    7,
                    12,
                    13,
                    5,
                    0,
                    ptr::null(),
                    available,
                    count,
                    out,
                    len,
                    w,
                    r,
                )
            }
        };
        let newest = object(latest(ptr::null(), 0));
        assert_eq!(
            (&newest["date"], &newest["issue"]),
            (&json!("2026-07-12"), &json!("1200"))
        );
        let available = [issue(11, "1800"), issue(12, "0600")];
        let served = object(latest(available.as_ptr(), 2));
        assert_eq!(served["issue"], "0600");
        let spec = catalog::ops_ultra_sp3(
            AnalysisCenter::IgsUlt,
            ProductDate::new(2026, 7, 12).unwrap(),
            None,
            Some("0600"),
        )
        .unwrap();
        assert_eq!(served["filename"], spec.canonical_filename().unwrap());
        assert_eq!(served["url"], spec.archive_url().unwrap());
        assert!(refused(latest(available.as_ptr(), 0)).contains("available_issues"));
        let old = [issue(1, "0600")];
        refused(latest(old.as_ptr(), 1));

        let time = text("0600");
        let places = object(|out, len, w, r| {
            sidereon_data_ultra_sp3_locations_json(
                center.as_ptr(),
                2026,
                7,
                12,
                time.as_ptr(),
                out,
                len,
                w,
                r,
            )
        });
        assert_eq!(places[0]["url"], served["url"]);
        assert_eq!(places[0]["compression"], "gzip");
    }
}

#[test]
fn map_dates_follow_the_offset_of_the_center() {
    unsafe {
        for (code, days) in [("cod_prd1", 0), ("cod_prd2", 1)] {
            let center = text(code);
            let mut offset = 9;
            assert_eq!(
                sidereon_data_predicted_day_offset(center.as_ptr(), &mut offset),
                SidereonStatus::Ok
            );
            assert_eq!(offset, days);
            let dates = object(|out, len, w, r| {
                sidereon_data_gim_date_candidates_json(
                    center.as_ptr(),
                    2026,
                    3,
                    1,
                    2,
                    out,
                    len,
                    w,
                    r,
                )
            });
            let expected = if days == 0 {
                json!(["2026-03-01", "2026-02-28", "2026-02-27"])
            } else {
                json!(["2026-03-02", "2026-03-01", "2026-02-28"])
            };
            assert_eq!(dates, expected);
        }
    }
}

fn identity(center: &str, day: u8, issue: Option<&str>) -> SidereonProductIdentity {
    let center = text(center);
    let issue = issue.map(text);
    let mut identity = MaybeUninit::uninit();
    unsafe {
        assert_eq!(
            sidereon_data_product_identity(
                center.as_ptr(),
                SidereonProductFamily::Sp3 as u32,
                2026,
                7,
                day,
                ptr::null(),
                issue.as_ref().map_or(ptr::null(), |issue| issue.as_ptr()),
                identity.as_mut_ptr(),
            ),
            SidereonStatus::Ok
        );
        identity.assume_init()
    }
}

fn filename(identity: &SidereonProductIdentity) -> String {
    unsafe { CStr::from_ptr(identity.official_filename.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

#[test]
fn a_listing_gives_its_objects_and_the_first_published_product() {
    let products = [
        identity("esa_ult", 12, Some("1200")),
        identity("esa_ult", 12, Some("0600")),
        identity("esa_ult", 12, Some("0000")),
    ];
    let row = |identity| {
        format!(
            "-rw-r--r--   1 ftp      ftp        812345 Jul 12 06:51 {}.gz\n",
            filename(identity)
        )
    };
    let listing = text(&format!("{}{}", row(&products[2]), row(&products[1])));
    unsafe {
        let objects = object(|out, len, w, r| {
            sidereon_data_parse_archive_listing_json(listing.as_ptr(), out, len, w, r)
        });
        let expected = catalog::parse_archive_listing(listing.to_str().unwrap()).unwrap();
        assert_eq!(objects.as_array().unwrap().len(), 2);
        assert_eq!(objects[0]["path"], expected[0].path);
        assert_eq!(objects[0]["observed_at"], json!(expected[0].observed_at));
        let page = text("<html>moved</html>");
        refused(|out, len, w, r| {
            sidereon_data_parse_archive_listing_json(page.as_ptr(), out, len, w, r)
        });

        let first = |count, listing: *const c_char| {
            let (mut found, mut index) = (true, 9);
            let status = sidereon_data_resolve_first_published(
                products.as_ptr(),
                count,
                listing,
                &mut found,
                &mut index,
            );
            (status, found, index)
        };
        assert_eq!(first(3, listing.as_ptr()), (SidereonStatus::Ok, true, 1));
        assert_eq!(first(1, listing.as_ptr()), (SidereonStatus::Ok, false, 0));
        assert_eq!(
            first(0, listing.as_ptr()),
            (SidereonStatus::InvalidArgument, false, 0)
        );
        assert!(last_error().contains("identities must not be empty"));

        let time = text("0600");
        let mut minutes = 0;
        let mut age = |hour| {
            let status = sidereon_data_published_issue_age_minutes(
                2026,
                7,
                12,
                time.as_ptr(),
                2026,
                7,
                12,
                hour,
                30,
                59,
                &mut minutes,
            );
            (status, minutes)
        };
        assert_eq!(age(8), (SidereonStatus::Ok, 150));
        assert_eq!(age(5), (SidereonStatus::Ok, -30));
        assert_eq!(age(24), (SidereonStatus::InvalidArgument, 0));
    }
}

#[test]
fn station_terrain_and_space_weather_names_are_those_of_the_engine() {
    unsafe {
        let station = text("WTZR00DEU");
        let sample = text("30S");
        for sample in [ptr::null(), sample.as_ptr()] {
            let file = object(|out, len, w, r| {
                sidereon_data_station_observations_json(
                    station.as_ptr(),
                    2020,
                    6,
                    25,
                    sample,
                    out,
                    len,
                    w,
                    r,
                )
            });
            let date = ProductDate::new(2020, 6, 25).unwrap();
            assert_eq!(
                file["filename"],
                catalog::station_obs_filename("WTZR00DEU", date, "30S").unwrap()
            );
            assert_eq!(
                file["url"],
                catalog::station_obs_url("WTZR00DEU", date, "30S").unwrap()
            );
            assert_eq!(file["protocol"], "https");
        }
        let short = text("WTZR");
        refused(|out, len, w, r| {
            sidereon_data_station_observations_json(
                short.as_ptr(),
                2020,
                6,
                25,
                ptr::null(),
                out,
                len,
                w,
                r,
            )
        });

        for (product, core) in [
            (
                SidereonSpaceWeatherProduct::All,
                catalog::SpaceWeatherProduct::All,
            ),
            (
                SidereonSpaceWeatherProduct::Last5Years,
                catalog::SpaceWeatherProduct::Last5Years,
            ),
        ] {
            let file = object(|out, len, w, r| {
                sidereon_data_space_weather_json(product as u32, out, len, w, r)
            });
            assert_eq!(file["code"], core.code());
            assert_eq!(file["filename"], catalog::space_weather_filename(core));
            assert_eq!(file["url"], catalog::space_weather_archive_url(core));
            assert_eq!(
                file["cache_relpath"],
                catalog::space_weather_cache_relpath(core)
            );
        }
        refused(|out, len, w, r| sidereon_data_space_weather_json(2, out, len, w, r));

        let (mut lat, mut lon) = (0, 0);
        assert_eq!(
            sidereon_data_terrain_tile_index(-0.5, 7.25, &mut lat, &mut lon),
            SidereonStatus::Ok
        );
        assert_eq!((lat, lon), (-1, 7));
        let tile =
            object(|out, len, w, r| sidereon_data_terrain_tile_json(lat, lon, out, len, w, r));
        assert_eq!(tile["tile_id"], "S01E007");
        assert_eq!(tile["url"], catalog::skadi_archive_url(-1, 7).unwrap());
        assert_eq!(
            tile["dted_cache_relpath"],
            catalog::dted_cache_relpath(-1, 7).unwrap()
        );
        assert_eq!(
            sidereon_data_parse_terrain_tile_id(text("S01E007").as_ptr(), &mut lon, &mut lat),
            SidereonStatus::Ok
        );
        assert_eq!((lon, lat), (-1, 7));
        assert_eq!(
            sidereon_data_parse_terrain_tile_id(text("S1E7").as_ptr(), &mut lat, &mut lon),
            SidereonStatus::InvalidArgument
        );
        assert_eq!(
            sidereon_data_terrain_tile_index(91.0, 7.0, &mut lat, &mut lon),
            SidereonStatus::InvalidArgument
        );
        refused(|out, len, w, r| sidereon_data_terrain_tile_json(90, 7, out, len, w, r));
    }
}

#[test]
fn a_height_tile_is_converted_to_dted() {
    let mut heights = vec![0u8; 3601 * 3601 * 2];
    heights[..2].copy_from_slice(&123i16.to_be_bytes());
    heights[2..4].copy_from_slice(&i16::MIN.to_be_bytes());
    unsafe {
        let tile = bytes(|out, len, w, r| {
            sidereon_data_hgt_to_dted(46, 7, heights.as_ptr(), heights.len(), out, len, w, r)
        });
        assert_eq!(tile.len(), 25_981_042);
        assert!(tile == catalog::hgt_to_dted(46, 7, &heights).unwrap());
        assert!(refused(|out, len, w, r| {
            sidereon_data_hgt_to_dted(46, 7, heights.as_ptr(), 10, out, len, w, r)
        })
        .contains("expected 25934402, got 10"));
        refused(|out, len, w, r| {
            sidereon_data_hgt_to_dted(90, 7, heights.as_ptr(), heights.len(), out, len, w, r)
        });
    }
}

#[test]
fn a_commit_record_ties_bytes_to_their_identity() {
    let product_identity = identity("esa_ult", 12, Some("0600"));
    let other = identity("esa_ult", 12, Some("1200"));
    let entry = text("00112233445566778899aabbccddeeff");
    let source = SidereonDistributionSource::Direct as u32;
    let (product, archive, provenance) = (b"orbit", b"packed orbit", b"{}");
    unsafe {
        let build = |entry: *const c_char, source| {
            let identity = &product_identity;
            move |out, len, w, r| {
                sidereon_exact_cache_build_commit_record(
                    identity,
                    source,
                    entry,
                    product.as_ptr(),
                    product.len(),
                    archive.as_ptr(),
                    archive.len(),
                    provenance.as_ptr(),
                    provenance.len(),
                    out,
                    len,
                    w,
                    r,
                )
            }
        };
        let record = bytes(build(entry.as_ptr(), source));
        let short = text("0011");
        refused(build(short.as_ptr(), source));
        refused(build(entry.as_ptr(), 99));

        let digest = bytes(|out, len, w, r| {
            sidereon_exact_cache_identity_sha256(&product_identity, out, len, w, r)
        });
        assert_eq!(digest.len(), 64);

        let check = |identity: &SidereonProductIdentity, product: &[u8]| {
            let mut commit = MaybeUninit::<SidereonExactCacheCommit>::uninit();
            let status = sidereon_exact_cache_verify_commit_record(
                identity,
                source,
                record.as_ptr(),
                record.len(),
                product.as_ptr(),
                product.len(),
                archive.as_ptr(),
                archive.len(),
                provenance.as_ptr(),
                provenance.len(),
                commit.as_mut_ptr(),
            );
            (status, commit.assume_init())
        };
        let (status, commit) = check(&product_identity, product);
        assert_eq!(status, SidereonStatus::Ok);
        assert_eq!(CStr::from_ptr(commit.entry_id.as_ptr()), entry.as_c_str());
        assert_eq!(
            CStr::from_ptr(commit.identity_sha256.as_ptr()).to_bytes(),
            digest
        );
        assert_eq!(commit.distribution_source, source);
        assert_eq!(
            (
                commit.product_byte_length,
                commit.archive_byte_length,
                commit.provenance_byte_length
            ),
            (5, 12, 2)
        );
        for (identity, product) in [(&product_identity, &b"0rbit"[..]), (&other, &product[..])] {
            let (status, commit) = check(identity, product);
            assert_eq!(status, SidereonStatus::InvalidArgument);
            assert_eq!(commit.entry_id[0], 0);
        }
    }
}
