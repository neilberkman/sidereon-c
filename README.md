# sidereon (C)

Version 4.19.0 uses the published `sidereon` and `sidereon-core` 4.19.0 releases.

GNSS and astrodynamics for C. Propagate satellites, predict passes, solve
precise positions (SPP / RTK / PPP), and work with coordinate frames, time, and
the orbital-data formats the field actually exchanges.

This repository is the C ABI interface to sidereon. The engine is a Rust core,
compiled here into one self-contained library plus one generated header. There
is no Rust runtime to install. The binding adds no modeling of its own.
A solve returns exactly the numbers the engine computes, in the C idiom
you already use (opaque handles, integer status codes, caller-owned output
buffers). The numbers are reference-validated: the
SGP4 propagator is a port of David Vallado's reference implementation, bit-exact
to it, and the positioning stack is checked against IGS products.

## Build

```sh
python3 install.py --prefix "$HOME/.local"
export PKG_CONFIG_PATH="$HOME/.local/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
cc prog.c $(pkg-config --cflags --libs sidereon)
```

Include `<sidereon.h>`. Use `sidereon-static` for the archive and its system
libraries. With `sidereon`, `--static` adds the system libraries but the
linker can still choose the shared library. After moving the prefix, use
`--define-prefix` with older pkg-config. For paths with spaces, let `xargs`
read the escaping.

```sh
pkg-config --define-prefix --cflags --libs sidereon-static | xargs cc prog.c
```

For CMake 3.18 or later, set `CMAKE_PREFIX_PATH` to the prefix and use

```cmake
find_package(Sidereon 4.18 CONFIG REQUIRED)
target_link_libraries(my_program PRIVATE Sidereon::sidereon)
```

The default target uses `Sidereon::sidereon_shared` when installed and
`Sidereon::sidereon_static` otherwise. Both targets can be used directly.
With CMake 3.24 or later, `add_subdirectory(path/to/sidereon-c)` in place
of `find_package` builds a private copy at configure time.

The installer uses Python 3.8 or later and runs Cargo in release mode.
It asks rustc for the target's system libraries. Use `--target` for a Rust
target triple and `--static-only` to install just the archive and its support
files. Rust's default musl targets produce only the archive. Set `DESTDIR`
to stage the prefix. After moving it, point pkg-config or CMake at the new
location before linking. On Unix, avoid commas in a CMake prefix because
CMake can split the runtime library path at a comma. The pkg-config files
support commas in the prefix.

Use one prefix per installation. Repeating the same install refreshes the
files listed in `share/sidereon/files.json`. Use `--replace` to change the
version, subjects or shared library choice, take over existing Sidereon
files or repair an interrupted installation. This removes the previous
files first. Programs that need omitted functions will stop working.

On macOS the install name is `@rpath/libsidereon.<major>.dylib`. On Linux
the SONAME is `libsidereon.so.<major>`. On Windows put the prefix's `bin`
on `PATH` for `sidereon.dll`. Import libraries go in `lib` (`sidereon.lib`
for MSVC, `libsidereon.dll.a` for MinGW). The archive goes in `lib`, except
on MSVC where it goes in `lib/static` to avoid a name conflict.
For `cl`, use `pkg-config --msvc-syntax` and pass the `--libs` output after `/link`.

For a Cargo-only build, `cargo build --release` writes the libraries to
`target/release`. The [committed header](bindings/c/include/sidereon.h)
defines `SIDEREON_VERSION_STRING`, `SIDEREON_VERSION_MAJOR`,
`SIDEREON_VERSION_MINOR` and `SIDEREON_VERSION_PATCH`.
[Regenerate it](bindings/c/README.md#build) only after changing the C API.

### Smaller builds by subject

The default shared library includes everything. For a smaller one, select
subjects at installation. All selections include time, frames, Earth
orientation, GNSS identifiers and almanacs, SP3, RINEX navigation and clocks,
broadcast fitting and comparison, and geometry.

```sh
python3 install.py --prefix "$HOME/.local/sidereon-orbits" --subjects orbits
```

| Selection | Includes | Stripped shared library on macOS arm64 |
| --- | --- | ---: |
| `orbits` | SGP4, propagation, forces, passes, orbit fitting and scoring, CCSDS, SPK, attitude and conjunctions | 18.8 MB |
| `positioning` | Observation formats, SSR and other corrections, SPP, RTK, PPP, velocity, integrity, geodesy and terrain | 23.1 MB |
| `orbits,positioning` | Both subjects together | 34.0 MB |
| Default | Both subjects plus scenarios, fusion, inertial navigation, tracking, clock stability, advanced signal analysis and download planning | 35.8 MB |

The installer links the selected functions from the archive with the target
C compiler. Set `CC` for a cross-compiler or use a Visual Studio developer
prompt for MSVC. All selections use the same `sidereon.h`. Calling an omitted
function from the shared library gives a link error naming that function.

The archive is always full, so `--subjects` and `--static-only` cannot be combined. With dead stripping the linker takes only what a program uses (4.0 MB for SPP and 0.4 MB for SGP4 on macOS arm64).

`pkg-config --variable=subjects sidereon` and the CMake list `Sidereon_SUBJECTS`
describe the shared library. They are empty for an archive-only installation.
Use `find_package(Sidereon CONFIG REQUIRED COMPONENTS orbits)` to check for
a subject, or require `full` for the entire API. To select the static target
and accept all three components, set `Sidereon_USE_STATIC_LIBS` to `ON` before
the first `find_package` call. A child directory inherits that target and
cannot switch it to another library.

## Exact GNSS product sources

Product identity and distribution are separate. The pure C functions derive a
catalog identity or one explicitly selected public location without performing
network or file IO:

```c
SidereonProductIdentity identity;
SidereonStatus status = sidereon_data_product_identity(
    "cod",
    SIDEREON_PRODUCT_FAMILY_SP3,
    2026, 7, 12,
    NULL,  /* catalog default cadence */
    NULL,  /* no issue time */
    &identity
);

SidereonDistributionLocation location;
status = sidereon_data_distribution_location(
    "cod",
    SIDEREON_PRODUCT_FAMILY_SP3,
    2026, 7, 12,
    NULL,
    NULL,
    SIDEREON_DISTRIBUTION_SOURCE_NASA_CDDIS,
    &location
);

const SidereonProductIdentity expected[] = {identity};
const SidereonProductIdentity available[] = {identity};
status = sidereon_data_validate_exact_product_set(expected, 1, available, 1);

SidereonSolutionClass solution_class;
status = sidereon_data_product_solution_class(
    "igs", SIDEREON_PRODUCT_FAMILY_SP3, &solution_class
);  /* FINAL; IGS RINEX_NAVIGATION is BROADCAST */

SidereonSp3ContentStartConvention start_convention;
int64_t start_offset_s;
status = sidereon_data_sp3_content_start_convention(
    "gfz_ult", 2022, 9, 7, "0300", &start_convention, &start_offset_s
);  /* FILENAME_EPOCH_MINUS_ONE_DAY; -86400 */

size_t sample_count;
size_t sample_written;
status = sidereon_data_supported_samples(
    "gfz_ult", SIDEREON_PRODUCT_FAMILY_SP3, 2021, 5, 15, "0000",
    NULL, 0, &sample_written, &sample_count
);  /* sample_count == 2; allocate exactly that many records, then call again */
```

`identity.official_filename` is the exact decompressed standard-product name.
`location` records the selected source, public URL, archive filename, and
transport compression. Switching from CDDIS to the direct location cannot
change publisher, solution class, campaign, issue, date, cadence, family, or
format. Unsupported combinations return `SIDEREON_STATUS_INVALID_ARGUMENT` and
the typed core detail through `sidereon_last_error_message`.

IGS combined-final SP3 identity is date-aware: historical CDDIS locations use
`igs<week><day>.sp3.Z` with
`SIDEREON_ARCHIVE_COMPRESSION_UNIX_COMPRESS`, while current CDDIS and direct-BKG
locations use the long filename and gzip. Historical direct-BKG layout is not
modeled and is rejected rather than guessed. `sidereon_data_default_sample_for_date`
returns the published cadence for a specific date, including GFZ rapid SP3's
2021 change from `15M` to `05M`. `sidereon_data_supported_samples` reports the
complete date- and issue-aware set via a two-call caller-buffer/count contract;
the GFZ ultra-rapid overlap above returns `15M` and `05M`, while its `2100`
issue returns only `15M`. Product constructors reject any cadence outside that
set. `sidereon_data_product_solution_class`
distinguishes the IGS final-SP3 and broadcast-navigation product families.
`sidereon_data_sp3_content_start_convention` reports the cataloged relationship
between an SP3 filename epoch and its required first content epoch. It validates
the issues of centers with issue times strictly and returns both the typed convention and signed
seconds offset; exact requests built from identities apply the same catalog fact
without allowing a caller override.

Product derivation is bounded by the publicly evidenced eras: ESA final
SP3/clock starts 2014-01-05, GFZ rapid SP3/clock starts 2020-05-13, GFZ
ultra-rapid starts 2020-10-06, ESA ultra-rapid starts 2022-10-04, and IGS and
CODE ultra-rapid long names start with GPS week 2238. GFZ ultra-rapid defaults
change from `15M` to `05M` on 2021-05-16. ESA ultra-rapid defaults are `15M`
through the 2025-02-02 `0600` issue and `05M` from the `1200` issue; the
date-only query reports the start-of-day (`0000`) default. CDDIS rejects
unmodeled pre-week-2238 long-name SP3/IONEX locations; the modeled legacy IGS
final `.sp3.Z` family remains available. ESA `ESA0MGNFIN` final SP3 is
direct-only because the catalog does not substitute a different CDDIS family.

The exact-set gate rejects an empty declaration, duplicates, missing products,
and undeclared products. It compares all identity fields, so same-filename
prediction tiers remain distinct. Start dependent processing only after it
returns `SIDEREON_STATUS_OK`. For SP3 observed/predicted timing, use
`sidereon_sp3_prediction_summary`; do not infer the boundary from issue times or
catalog fields.

After acquiring and validating every SP3 input, describe each contributor with
`SidereonSp3ArtifactIdentity`: requested and resolved identities, distributor,
official filename, decompressed and archive SHA-256/length pairs, and archive
compression. `sidereon_sp3_merge_input_identity` validates those records with
the complete `SidereonSp3MergeOptions` and returns a schema version plus a
stable ID. Contributor enumeration order does not affect mean or median IDs.
Precedence IDs bind the original order because it determines source priority.
Changing an artifact or any effective merge control changes the ID. The record
intentionally has no URL, credential, cache path, retrieval timestamp, or HTTP
metadata fields. Use the usual NULL/zero first call to query the stable-ID
buffer length.

The C interface deliberately leaves HTTP, Earthdata credentials, retries, and
transport decompression to the caller. It exposes exact SP3 validation below.
Callers validate other product formats.

The exact product cache needs Linux or macOS. On Windows
`sidereon_exact_cache_open` returns `SIDEREON_STATUS_INVALID_ARGUMENT` and
reports that the platform is unsupported. On Linux and macOS, after validation,
`sidereon_exact_cache_open` acquires the bounded native writer lock.
`sidereon_exact_cache_publish` commits product, archive, and provenance bytes
as one immutable transaction. Locked and unlocked reads return only a complete
digest-verified entry, and `sidereon_exact_cache_cleanup` removes abandoned
entries only under the held lock. Entry accessors copy its authenticated bytes,
paths, and immutable transaction identifier. Use
`sidereon_data_product_identity_cache_key` when constructing a portable cache
layout.

The decisions of a fetch are available without a transport.
`SidereonAcquisitionFailureKind` names its failures as fetch reports do;
`sidereon_acquisition_failure_kind_from_status` reads one from an HTTP status, and
`sidereon_acquisition_failure_outcome` says how it counts for the next source.
`sidereon_product_request_target` checks the first address of a request and
`sidereon_resolve_product_redirect` every redirect; the returned target states
the URL to request and which credentials that request may carry.
`sidereon_catalog_source_action` and `sidereon_summarize_catalog_sources` decide
over an ordered list of sources for one exact product,
`sidereon_candidate_walk_step` over several candidates from the newest to the
oldest. In the full library, `sidereon_common_issue_plan_*` finds the newest
issue that several centers have. Every center whose catalog entry lists
issues takes part: the ultra-rapid ones and `wum_nrt` with its hourly issues. For
the cache, `sidereon_data_product_cache_relpath` gives the path of an entry and
`sidereon_data_product_cache_lookup_alternatives` the other identities whose
entry may hold the same product under another format version.
`sidereon_exact_cache_flight_begin` and `sidereon_exact_cache_flight_poll` are
the single-flight open for callers with their own scheduler; no call sleeps.
`sidereon_exact_cache_prune` removes committed entries by age and total size,
with a dry run and a report.

HTTP and credentials remain caller-managed, but exact SP3 content validation is
available before publication to a cache or downstream use:

```c
SidereonExactSp3Request *request = NULL;
SidereonSp3 *sp3 = NULL;
SidereonExactSp3Coverage coverage;

status = sidereon_sp3_exact_request_from_identity(&identity, &request);
if (status == SIDEREON_STATUS_OK) {
    status = sidereon_sp3_load_exact(bytes, byte_count, request, &sp3, &coverage);
}
sidereon_sp3_exact_request_free(request);
/* ... use sp3 only after SIDEREON_STATUS_OK ... */
sidereon_sp3_free(sp3);
```

The exact gate checks the requested cadence and span against the SP3 header and
regular parsed epoch grid, accepts the specified half-open and inclusive
boundary forms, binds catalog identities to their official producing agency,
and treats malformed or mismatched bytes as a terminal error. The existing
`sidereon_sp3_load` remains the permissive general reader. Its raw
`sidereon_sp3_declared_epoch_count` and
`sidereon_sp3_declared_start_j2000_seconds` accessors expose the independent
line-1 evidence used by exact validation.

### SP3 interpolation policy and gap threshold factor

By default, SP3 products, samples and stored interpolants use RTKLIB's eleven-node
orbit interpolation in metres. A complete stencil can span an irregular
interval, and queries can extend up to 900 seconds past either end. A
non-default gap factor selects contiguous arcs. Parsed SP3 products,
sample-backed sources and their stores interpolate clocks linearly, and a
missing clock at either end of the interval gives no clock. Stores use
version 3, or version 6 for UTC and GLONASS products, which retains
chronological spacing across leap boundaries. Version 1 and 2 stores remain
readable and use cubic clock splines within each arc.

Nonpositive factors select the default of 1.5 (`DEFAULT_GAP_THRESHOLD_FACTOR`).
Positive factors must be finite and greater than 1.0. Invalid values,
including NaN, return `SIDEREON_STATUS_INVALID_ARGUMENT`.

- **SP3 loading**: `sidereon_sp3_load_with_gap_threshold_factor` and `sidereon_sp3_load_exact_with_gap_threshold_factor` configure the loaded product's interpolation policy. The standard `sidereon_sp3_load` and `sidereon_sp3_load_exact` delegate using the core default.
- **Product policy queries**: `sidereon_sp3_gap_threshold_factor` writes the product's effective factor to a caller-supplied `double *`.
- **Continuity checks**: `sidereon_sp3_check_continuity_with_gap_threshold_factor` and `sidereon_sp3_continuity_verdict_json_with_gap_threshold_factor` append the optional factor to configure `ContinuityOptions.interpolation` for hold-out residual replay. The JSON of a verdict holds the whole report of the same check under `report`. `sidereon_sp3_merge_v2` takes the tolerance that follows the orbit for the check of the merged product.
- **Precise ephemeris samples & interpolants**: `sidereon_precise_ephemeris_samples_from_samples_with_gap_threshold_factor`, `sidereon_precise_ephemeris_samples_gap_threshold_factor`, `sidereon_precise_ephemeris_interpolant_from_samples_with_gap_threshold_factor`, and `sidereon_precise_ephemeris_interpolant_gap_threshold_factor` apply and report the same policy on canonical sample-backed handles.
- **Precise-interpolant store artifacts**: `sidereon_precise_interpolant_artifact_gap_threshold_factor` reads the factor recorded in an artifact's header.

For CDDIS, send caller-managed credentials only to
NASA's documented hosts, remove URL queries from logs/provenance, reject HTML
success bodies, validate content length and the advertised transport compression
(`gzip` or historical Unix-compress), and parse the result with
`sidereon_sp3_load_exact` (or the general `sidereon_sp3_load`) or
`sidereon_ionex_load`. NASA's public access
documentation is at
[CDDIS archive access](https://www.earthdata.nasa.gov/centers/cddis-daac/archive-access)
and [Earthdata Login data access](https://urs.earthdata.nasa.gov/documentation/for_users/data_access/curl_and_wget).

## Options and defaults

Fill an option struct with its `_init` or `_default` function and then change
fields. These functions write the engine's defaults. A struct filled with zeros
is not the default: a zero is a stated value, for example DP54 for an
integrator, AFSPC for an SGP4 mode, or an output that is off.

```c
SidereonAcquisitionOptions options;
if (sidereon_acquisition_options_init(&options) == SIDEREON_STATUS_OK) {
    options.doppler_step_hz = 250.0;
}
```

## Example: a single-point positioning solve

A complete program with no external data files. It loads a trimmed SP3 precise
orbit product from an in-memory buffer, feeds in six GPS L1 pseudoranges, and
prints the receiver position in ECEF metres. Every fallible call returns
`SIDEREON_STATUS_OK`; on anything else, `sidereon_last_error_message` gives the
reason. Each handle gets a matching `_free`.

```c
#include <stdio.h>
#include <stdint.h>
#include <string.h>
#include "sidereon.h"

/* Precise orbits (SP3-c), trimmed to the satellites and epoch below. */
static const char SP3[] =
    "#cP2020  6 24  9 45  0.00000000      19 TRACK IGb14 FIT GRGS\n"
    "## 2111 259200.00000000   900.00000000 59024 0.0000000000000\n"
    "+    6   G08G10G16G18G20G21  0  0  0  0  0  0  0  0  0  0  0\n"
    "+          0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n"
    "+          0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n"
    "+          0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n"
    "+          0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n"
    "++         4  4  4  4  4  4  0  0  0  0  0  0  0  0  0  0  0\n"
    "++         0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n"
    "++         0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n"
    "++         0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n"
    "++         0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0  0\n"
    "%c M  cc GPS ccc cccc cccc cccc cccc ccccc ccccc ccccc ccccc\n"
    "%c cc cc ccc ccc cccc cccc cccc cccc ccccc ccccc ccccc ccccc\n"
    "%f  0.0000000  0.000000000  0.00000000000  0.000000000000000\n"
    "%f  0.0000000  0.000000000  0.00000000000  0.000000000000000\n"
    "%i    0    0    0    0      0      0      0      0         0\n"
    "%i    0    0    0    0      0      0      0      0         0\n"
    "/* CNES/CLS/GRGS - TOULOUSE,FRANCE - Contact : igs-ac@cls.fr\n"
    "/* PCV:IGS14_2108 OL/AL:FES2012  NONE     NN ORB:CoN CLK:CoN\n"
    "/* CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC\n"
    "/* CCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCCC\n"
    "*  2020  6 24  9 45  0.00000000\n"
    "PG08   4643.904912 -24162.558516  -9650.049610    -38.635183\n"
    "PG10  17886.671789   3039.006353 -19391.393793   -380.478330\n"
    "PG16   3673.608258 -18933.969815  17839.814705   -174.352223\n"
    "PG18  23700.127530   6507.753313  10093.688366    228.808891\n"
    "PG20  21015.602926  12381.822675 -10856.524893    527.448122\n"
    "PG21  26299.269767  -2460.995007    716.844563     15.508264\n"
    "*  2020  6 24 10  0  0.00000000\n"
    "PG08   5254.320976 -24937.345008  -6980.386897    -38.636691\n"
    "PG10  19010.269319   4866.851618 -17921.084337   -380.488198\n"
    "PG16   4860.112779 -17100.303698  19364.987730   -174.356395\n"
    "PG18  22418.061092   6785.447511  12538.206018    228.818132\n"
    "PG20  21540.808052  13373.630254  -8364.466576    527.447968\n"
    "PG21  26177.802655  -2146.941378   3560.974533     15.512752\n"
    "*  2020  6 24 10 15  0.00000000\n"
    "PG08   5710.564170 -25453.105280  -4188.721104    -38.638443\n"
    "PG10  20115.189466   6485.476927 -16142.894217   -380.498119\n"
    "PG16   6226.321564 -15204.115225  20546.504507   -174.360500\n"
    "PG18  20889.343380   7160.242478  14767.111628    228.827365\n"
    "PG20  21908.611100  14137.388789  -5730.669927    527.447926\n"
    "PG21  25760.514626  -1769.431822   6343.514786     15.516981\n"
    "*  2020  6 24 10 30  0.00000000\n"
    "PG08   6042.284075 -25684.525952  -1323.814227    -38.640412\n"
    "PG10  21159.408012   7879.460815 -14087.964262   -380.507982\n"
    "PG16   7759.098529 -13294.312785  21364.232984   -174.364502\n"
    "PG18  19148.071571   7657.452624  16742.023312    228.836711\n"
    "PG20  22085.133601  14686.270178  -2999.737823    527.447449\n"
    "PG21  25067.475736  -1296.107146   9017.301047     15.521531\n"
    "*  2020  6 24 10 45  0.00000000\n"
    "PG08   6283.596097 -25614.361768   1564.242656    -38.641756\n"
    "PG10  22100.268611   9041.937175 -11792.020438   -380.517890\n"
    "PG16   9436.967444 -11417.672716  21804.746560   -174.368582\n"
    "PG18  17234.002467   8295.952772  18428.910848    228.845896\n"
    "PG20  22041.002117  15040.256156   -217.934016    527.447614\n"
    "PG21  24126.033756   -698.817607  11537.888708     15.525474\n"
    "*  2020  6 24 11  0  0.00000000\n"
    "PG08   6471.529324 -25234.155183   4424.947554    -38.642177\n"
    "PG10  22896.131923   9974.623387  -9294.735744   -380.527755\n"
    "PG16  11230.846890  -9617.105625  21861.506015   -174.372582\n"
    "PG18  15191.136796   9087.282030  19798.684014    228.855179\n"
    "PG20  21752.562074  15225.214120   2567.564373    527.447459\n"
    "PG21  22969.651026     45.186775  13864.197409     15.529722\n"
    "*  2020  6 24 11 15  0.00000000\n"
    "PG08   6644.360327 -24544.616731   7208.313715    -38.643219\n"
    "PG10  23507.988002  10687.523653  -6639.037631   -380.537732\n"
    "PG16  13105.095965  -7930.108701  21534.895433   -174.377072\n"
    "PG18  13066.149231  10035.038521  20827.696867    228.864441\n"
    "PG20  21202.891348  15271.756854   5309.432624    527.447520\n"
    "PG21  21636.563260    952.305394  15959.053118     15.534059\n"
    "*  2020  6 24 11 30  0.00000000\n"
    "PG08   6839.902243 -23555.650675   9865.783600    -38.644720\n"
    "PG10  23900.971736  11198.322998  -3870.373323   -380.547626\n"
    "PG16  15018.822256  -6387.464812  20832.117593   -174.381097\n"
    "PG18  10906.724082  11134.589308  21498.159124    228.873724\n"
    "PG20  20382.574992  15213.927788   7960.972253    527.447536\n"
    "PG21  20168.317061   2031.899012  17789.631146     15.538108\n"
    "*  2020  6 24 11 45  0.00000000\n"
    "PG08   7093.820244 -22286.025531  12351.111011    -38.645281\n"
    "PG10  24045.725638  11531.498375  -1035.945281   -380.557547\n"
    "PG16  16927.393599  -5012.236439  19766.958053   -174.385107\n"
    "PG18   8759.860313  12373.107746  21798.447374    228.883076\n"
    "PG20  19290.210666  15087.759974  10476.882192    527.447233\n"
    "PG21  18608.242309   3285.876753  19327.806335     15.542220\n"
    "*  2020  6 24 12  0  0.00000000\n"
    "PG08   7438.042916 -20762.704119  14621.192800    -38.647002\n"
    "PG10  23919.560682  11717.183156   1816.071269   -380.567404\n"
    "PG16  18784.088401  -3819.088286  18359.430195   -174.389524\n"
    "PG18   6670.210753  13729.937789  21723.310519    228.892428\n"
    "PG20  17932.623680  14929.762015  12814.016152    527.447354\n"
    "PG21  16999.913180   4708.560403  20550.418405     15.546299\n"
    "*  2020  6 24 12 15  0.00000000\n"
    "PG08   7899.334503 -19019.862023  16636.833344    -38.647763\n"
    "PG10  23507.373783  11789.829543   4637.317275   -380.577286\n"
    "PG16  20541.815806  -2813.957336  16635.315598   -174.393761\n"
    "PG18   4678.519090  15177.272097  21273.965621    228.901739\n"
    "PG20  16324.780780  14775.387488  14932.114622    527.446948\n"
    "PG21  15385.647811   6286.819595  21439.461249     15.550671\n"
    "*  2020  6 24 12 30  0.00000000\n"
    "PG08   8498.085463 -17097.635989  18363.427105    -38.649562\n"
    "PG10  22802.289648  11786.720063   7380.034276   -380.587160\n"
    "PG16  22154.836702  -1994.074300  14625.615492   -174.397842\n"
    "PG18   2820.214554  16681.118608  20458.082166    228.911022\n"
    "PG20  14489.402694  14657.545765  16794.499670    527.447051\n"
    "PG21  13805.092069   8000.463976  21982.204956     15.554459\n"
    "*  2020  6 24 12 45  0.00000000\n"
    "PG08   9247.369015 -15040.654467  19771.547156    -38.650484\n"
    "PG10  21806.004803  11746.384064   9997.833858   -380.596890\n"
    "PG16  23580.419142  -1348.326156  12365.929519   -174.402246\n"
    "PG18   1124.218120  18202.518914  19289.654667    228.920337\n"
    "PG20  12456.286563  14605.211454  18368.720568    527.447006\n"
    "PG21  12293.927824   9822.872282  22171.258698     15.558791\n"
    "*  2020  6 24 13  0  0.00000000\n"
    "PG08  10152.299669 -12896.410588  20837.430270    -38.651742\n"
    "PG10  20528.822194  11706.977946  12446.442268   -380.606741\n"
    "PG16  24780.366877   -857.936737   9895.777935   -174.406704\n"
    "PG18   -387.994051  19698.971935  17788.765433    228.929616\n"
    "PG20  10261.360393  14642.186916  19627.138333    527.447150\n"
    "PG21  10882.740798  11721.833118  22004.581485     15.563408\n"
    "*  2020  6 24 13 15  0.00000000\n"
    "PG08  11209.716830 -10713.543221  21543.351971    -38.652897\n"
    "PG10  18989.375629  11704.688739  14684.410767   -380.616599\n"
    "PG16  25722.366833   -497.431201   7257.882649   -174.411115\n"
    "PG18  -1703.034135  21126.008215  15981.241263    228.938925\n"
    "PG20   7945.502154  14786.067388  20547.437547    527.446927\n"
    "PG21   9596.077666  13660.568119  21485.446350     15.567441\n"
    "*  2020  6 24 13 30  0.00000000\n"
    "PG08  12408.203090  -8540.094231  21877.887705    -38.653740\n"
    "PG10  17214.054103  11772.219589  16673.782838   -380.626446\n"
    "PG16  26381.110092   -235.841125   4497.421430   -174.415665\n"
    "PG18  -2815.928687  22438.854161  13898.209721    228.948171\n"
    "PG20   5553.165699  15047.451338  21113.054383    527.446839\n"
    "PG21   8451.716682  15598.904800  20622.361836     15.572148\n"
    "*  2020  6 24 13 45  0.00000000\n"
    "PG08  13728.433306  -6421.809657  21836.058871    -38.653666\n"
    "PG10  15236.146433  11937.412720  18380.709769   -380.636302\n"
    "PG16  26739.150669    -38.100050   1661.268176   -174.419882\n"
    "PG18  -3730.115104  23594.121838  11575.562442    228.957546\n"
    "PG20   3130.863904  15429.429881  21313.510668    527.447015\n"
    "PG21   7460.170730  17494.563735  19428.952908     15.577088\n"
    "*  2020  6 24 14  0  0.00000000\n"
    "PG08  15143.837640  -4400.549449  21419.364822    -38.654444\n"
    "PG10  13094.736367  12222.060725  19776.006518   -380.646060\n"
    "PG16  26787.476793    133.425531  -1202.769329   -174.424084\n"
    "PG18  -4457.109220  24551.458779   9053.334699    228.966797\n"
    "PG20    725.565911  15927.378707  21144.644989    527.446993\n"
    "PG21   6624.436243  19304.522499  17923.801627     15.580392\n"
    "*  2020  6 24 14 15  0.00000000\n"
    "PG08  16621.549904  -2512.864913  20635.703989    -38.655549\n"
    "PG10  10833.387063  12640.950613  20835.640171   -380.655943\n"
    "PG16  26525.779980    317.327470  -4046.704331   -174.428345\n"
    "PG18  -5015.857646  25275.093632   6375.012002    228.975990\n"
    "PG20  -1616.930248  16529.064324  20608.733434    527.446900\n"
    "PG21   5939.995958  20986.417129  16130.246267     15.584692\n"
    "EOF\n";

int main(void) {
    char err[256];

    SidereonSp3 *sp3 = NULL;
    if (sidereon_sp3_load((const uint8_t *)SP3, strlen(SP3), &sp3)
        != SIDEREON_STATUS_OK) {
        sidereon_last_error_message(err, sizeof err);
        fprintf(stderr, "sp3 load: %s\n", err);
        return 1;
    }

    /* GPS L1 pseudoranges (m) for the satellites in view at the epoch. */
    SidereonObservation obs[] = {
        { "G08", 23825519.8 }, { "G10", 22717690.1 }, { "G16", 20478653.4 },
        { "G18", 21768335.2 }, { "G20", 21248327.7 }, { "G21", 20808709.8 },
    };
    SidereonSppInputs inputs = {
        .observations         = obs,
        .observation_count    = 6,
        .t_rx_j2000_s         = 646272000.0,
        .t_rx_second_of_day_s = 43200.0,
        .day_of_year          = 176.5,
        .initial_guess        = { 4.5e6, 0.5e6, 4.5e6, 0.0 },
        .ionosphere           = false,   /* geometry-only L1 solve */
        .troposphere          = false,
        .with_geodetic        = true,
    };

    SidereonSppSolution *sol = NULL;
    if (sidereon_solve_spp(sp3, &inputs, &sol) != SIDEREON_STATUS_OK) {
        sidereon_last_error_message(err, sizeof err);
        fprintf(stderr, "solve spp: %s\n", err);
        sidereon_sp3_free(sp3);
        return 1;
    }

    double xyz[3] = { 0 };
    if (sidereon_spp_solution_position(sol, xyz, 3) != SIDEREON_STATUS_OK) {
        sidereon_last_error_message(err, sizeof err);
        fprintf(stderr, "spp position: %s\n", err);
        return 1;
    }
    printf("ECEF m  %.3f %.3f %.3f\n", xyz[0], xyz[1], xyz[2]);
    /* 4484140.358 550576.574 4487570.622 */

    sidereon_spp_solution_free(sol);
    sidereon_sp3_free(sp3);
    return 0;
}
```

The other solvers follow the same pattern: a typed config in, an opaque solution
out, reader functions that copy scalars and positions into memory you own. Every
variable-length result uses one contract: call with a NULL buffer and length 0
to learn the required count, then call again with storage you own. Anything that
takes time takes UTC unix microseconds. The full surface (every struct, status
code, and per-function ownership note) lives in `bindings/c/include/sidereon.h`.

## Example: PROJ EGM96 vertical-grid interpolation

Load the public OSGeo `egm96_15.gtx` bytes with
`sidereon_geoid_grid_from_proj_egm96_gtx`, then call
`sidereon_geoid_grid_undulation_proj_rad`. The arithmetic argument is required:
choose `SIDEREON_PROJ_VGRIDSHIFT_ARITHMETIC_SEPARATE_MULTIPLY_ADD` for a PROJ
build without floating-point contraction, or
`SIDEREON_PROJ_VGRIDSHIFT_ARITHMETIC_FUSED_MULTIPLY_ADD` for a contracted build.
The two valid recipes can differ by one ULP.

Coordinate failures return `SIDEREON_STATUS_INVALID_ARGUMENT` plus a
`SidereonProjVgridshiftError` containing both the error category and the
offending coordinate. The function never panics, silently extrapolates, or
selects arithmetic from the host platform.

## Numerical force models and propagation

Build immutable force handles for central and J2 gravity, Sun and Moon gravity,
drag, solar and Earth radiation pressure, spherical harmonics, ECOM1, ECOM2,
and empirical RTN terms. A composite retains its components in evaluation
order. The same handles supply ordered parameter names and values, acceleration,
position and velocity derivatives, and parameter derivatives. Force evaluations
return finite values or typed errors. Non-finite inputs are refused when the
force reads them. The J2 acceleration and its position derivatives follow
Orekit's GCRF evaluation order.

Use `sidereon_propagate_state_with_force_model` to sample a numerical ephemeris
or `sidereon_propagate_state_with_dense_output` to propagate to one epoch and
request continuous DP5(4) output. Both take a built-in force configuration,
optional drag with fixed values or a space-weather table, and an ordered array
of additional force handles. The engine applies those forces after the
configured force and drag, as it does in force-parameter estimation. Pass
NULL and a zero count for an empty array. Use `sidereon_propagate_variational`
for state transitions and selected parameter sensitivities. Matrices are
returned in row-major order.

Initialized propagation settings use `SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC`.
Select `SIDEREON_PROPAGATION_INTEGRATOR_DP54` (0) for DP54 propagation.
The default `SIDEREON_INTEGRATION_METHOD_AUTOMATIC` chooses DP853 for
adaptive state and variational propagation, RK4 for fixed steps, and the
estimator default for orbit fits. For continuous interpolation, use
`sidereon_propagate_state_with_dense_output` or select DP54 explicitly.

The released state and covariance ephemeris functions reject nonpositive
initial steps with `SIDEREON_STATUS_INVALID_ARGUMENT`, even for an empty epoch list.

Numerical integration advances in elapsed TT, and public numerical epochs are
absolute TDB seconds past J2000. Drag uses UT1 for Earth orientation and UTC
for space weather. Solar radiation pressure defaults to apparent-disc
occultation with WGS84 oblate Earth and lunar occultation. The conical selector
uses Earth-only shadow geometry. Sun and Moon force inputs use GCRS axes.
Assign a JPL DE ephemeris or a daily IERS 2010 orientation provider through
`SidereonPropagationContext`. The covariance and built-in ephemeris entry
points with context also accept explicit radiation settings.

## Analytic orbits, gravity fields, and attitude

The Eckstein–Hechler and Brouwer–Lyddane propagators convert mean and osculating
elements and evaluate inertial states or ephemerides at TDB epochs. The
`*_with_orekit_terms` Brouwer–Lyddane entry points expose the Orekit zonal term
formulation for mean/osculating conversions and propagators. ICGEM fields
provide complete header names, static coefficients and uncertainties,
time-variable terms, tide-system conversion, and spherical harmonic models,
including `sidereon_spherical_harmonic_gravity_body_fixed_perturbation_at_si`
for degree-2+ SI potential (m²/s²) and perturbation acceleration (m/s²).
The geopotential uses the Holmes–Featherstone recursion. Body-fixed gravity
evaluations use TT for time-dependent coefficients.

The GNSS attitude routines expose spacecraft blocks, published yaw laws
(including `sidereon_gnss_attitude_law_galileo_iov_yaw_rate`), single-state
nominal yaw, and the DYB axes. Use `sidereon_gnss_attitude` or
`sidereon_gnss_attitude_with_turn_timing` (selecting `SidereonTurnTiming`:
`GEOMETRIC` or `OREKIT_SINGLE_EPOCH`) to evaluate a law along a trajectory at
TDB seconds past J2000. The default uses geometric turn timing. In nominal mode,
yaw and body axes follow Orekit's rotation. For sequential evaluations that reuse solved geometric turn windows across
epochs, create a `SidereonGnssAttitudeProvider` handle with
`sidereon_gnss_attitude_provider_new` and call
`sidereon_gnss_attitude_provider_{attitude,evaluation,attitude_batch,evaluation_batch,clear_cache,law,free}`,
or call the stateless batch functions `sidereon_gnss_attitude_batch` and
`sidereon_gnss_attitude_batch_with_turn_timing`. For sequential evaluations that
preserve Orekit's turn cache across epochs, create a stateful
`SidereonOrekitGnssAttitudeProvider` handle with
`sidereon_orekit_gnss_attitude_provider_new` and call
`sidereon_orekit_gnss_attitude_provider_attitude` or
`sidereon_orekit_gnss_attitude_provider_attitude_batch` (not concurrent on one
handle). Samples contain GCRF satellite position and geocentric Sun position in
metres, and satellite velocity in metres per second. The body and DYB axes are
also in GCRF; `SidereonGnssAttitudeEvaluation` exposes optional `nominal_yaw_rad`,
`orbit_angle_rad`, and `dyb` fields where the law supplies a finite attitude
even when those auxiliary quantities are undefined.

Create a trajectory from SP3, broadcast navigation, an orbit scoring source,
a GCRF Eckstein–Hechler or Brouwer–Lyddane propagator, or the continuous
DP5(4) output from `sidereon_propagate_state_with_dense_output` (or
`sidereon_propagate_state_with_dense_output_and_method`). Query its
inclusive TDB coverage with `sidereon_dense_output_coverage_tdb_seconds`.
Earth-fixed sources use the default TDB Earth orientation provider or an IERS 2010
provider supplied to the constructor. Their terrestrial coordinates must
align with the provider's ITRF. The velocity difference half step
is configurable in seconds of the source time scale. The Sun comes from the
analytic ephemeris by default or from a supplied JPL DE ephemeris. Samples
outside coverage return the typed `trajectory_unavailable` error. Some laws
also require samples around the requested epoch.

Each attitude trajectory retains its inputs, including the orbit source,
orientation provider, and Sun ephemeris. Their original handles may be freed
after the call that supplies them.

Eclipse routines provide Earth and Moon shadow fractions, status, position
gradients, and Orekit-exact metre-unit lighting ratios
(`sidereon_orekit_earth_lighting_ratio_m`,
`sidereon_orekit_moon_lighting_ratio_m`,
`sidereon_orekit_earth_moon_lighting_ratio_m`, and
`sidereon_orekit_earth_moon_shadow_fraction_m`). Solar radiation pressure can
also be constructed with explicit spacecraft area, mass, reference pressure,
and reference distance via
`sidereon_solar_radiation_pressure_with_pressure_and_spacecraft` and evaluated
with Orekit eclipse attenuation via
`sidereon_solar_radiation_pressure_acceleration_with_orekit_eclipse_m`.
Compare value records field by field and use the equality functions for opaque
values that support equality.

## Orbit scoring, force-parameter estimation, and reduced orbits

`sidereon_score_orbit` compares a predicted SP3, a broadcast orbit, or a
sampled trajectory against a reference SP3. Under the default inertial triad,
the reference SP3 state uses Hermite interpolation through up to 11 records
and the errors are projected onto the GCRF QSW frame with zero daily EOP
corrections and direct subdaily tidal corrections. Exact SP3 positions and
clocks are used at record epochs. For UTC sources that retain a UTC origin,
prediction horizons are measured in elapsed SI seconds. Pass a live
`SidereonIers2010EarthOrientationProvider` to
`sidereon_score_orbit_with_earth_orientation` to supply Earth orientation
for the inertial triad. The Earth-fixed triad uses finite differencing with
either scorer. Use `sidereon_score_orbit_with_hermite_reference` for Earth-fixed
Hermite interpolation and `sidereon_tnw_components` to project a position
difference onto the TNW frame. Reports include RTN, orbit-only
SISRE, clock and combined SISRE statistics in horizon bins, with coverage per
satellite and constellation. Predicted SP3 and broadcast sources retain their
products independently. Broadcast sources and attitude trajectories retain the
navigation message preference selected when they are created. Use the equality
functions to compare scoring options, frame reconciliation options, epoch
selections, and trajectory samples by value.

Numerical propagation and variational equations support explicit integrator
selection through `SidereonIntegrationMethod` (`RUNGE_KUTTA4`,
`DORMAND_PRINCE54`, `DORMAND_PRINCE853`) via
`sidereon_propagate_state_with_method`,
`sidereon_propagate_state_with_dense_output_and_method`, and
`sidereon_propagate_variational_v2`.
Select DP54 for a reusable dense interpolant. An explicit DP853 dense-output
request returns a typed invalid-argument error. Use
`sidereon_propagate_state_with_method` to sample the DP853 trajectory.

Fit an initial state and selected force parameters to inertial positions or
terrestrial SP3 observations with the orbit-parameter fitting functions.
The default normalized-QR Gauss–Newton fit uses Dormand–Prince 8(5,3)
(DP853) and agrees with Orekit 13.1.10's `BatchLSEstimator` on reference fits
with the same force models and ephemerides. The summary's `iterations`
counts Gauss–Newton steps, and `max_iterations` defaults to 40.

Both estimators honor an explicit `SidereonIntegratorOptionsV2.method`
when `has_method` is true. Otherwise, `integrator = SIDEREON_PROPAGATION_INTEGRATOR_RK4`
selects RK4, `SIDEREON_PROPAGATION_INTEGRATOR_DP54` selects DP54, and
`SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC` selects the estimator's
default (DP853 for normalized QR and DP54 for column-scaled). The V2 fit options embed `SidereonIntegratorOptionsV2` and
carry a `SidereonOrbitParameterEstimator` with the normalized-QR controls.
To select the 4.2.0 algorithm, use the column-scaled estimator, integrator
options from `sidereon_integrator_options_v2_default()`, and `max_iterations = 25`.

The
`sidereon_fit_{inertial,sp3_ecef}_orbit_parameters_with_formal_covariance{,_and_validity}`
entry points return a `SidereonFormalOrbitParameterFit` handle exposing both
the scaled fit and the unscaled physical formal covariance `(H^T W H)^-1`
(including zero-DOF arcs where the variance factor is absent).
`sidereon_formal_orbit_parameter_fit_evaluations` reports Orekit's evaluation
count, including the seed, for normalized-QR fits. The count is absent for
column-scaled fits.
`sidereon_orbit_parameter_fit_force_parameter_at` returns each force estimate
in list order with its name, initial and fitted values, and optional formal
standard deviation. Variable-length arrays and UTF-8 text report the full
required count when the caller supplies a short buffer.

State-only precise orbit fits default to normalized Gauss–Newton QR with
automatic trust-region fallback. Use `SidereonOrbitFitEstimator` (`AUTO`,
`NORMALIZED_QR`, `TRUST_REGION`), `SidereonTrustRegionSolve` (`NALGEBRA_LU`,
`OWNED_GAUSSIAN_FIRST_TIE`), `SidereonOrbitFitOptionsV2`
(`sidereon_orbit_fit_options_v2_init`,
`sidereon_orbit_fit_options_v2_trust_region`), and the five
`sidereon_fit_*_v2` entry points to select an estimator, trust-region linear
solver, or explicit integration method.

Default single-point positioning (SPP) uses RTKLIB demo5 `estpos` iteration,
while reduced-orbit fits and SPP trust-region stages use an unbounded
trust-region reflective solver with Reference BLAS/LAPACK 3.12.1. Its default
step is that of MINPACK's `lmpar`. The functions with a `subproblem` argument
or option also take SciPy's step, `SIDEREON_TRUST_REGION_SUBPROBLEM_SCI_PY`;
reduced-orbit fits and single-epoch solves have no option for it.

Reduced-orbit GCRS trust-region fitting is exposed via
`sidereon_reduced_orbit_fit_gcrs_trust_region` (using core's Netlib-compatible
numerics with caller-supplied parameter scales) and
`sidereon_reduced_orbit_position_velocity_gcrs_at_offset` for direct SI GCRS
position and velocity evaluation.

Where reduced-orbit functions read UT1, they refuse an instant outside the UT1
table. Their forms ending in `_with_validity` use the long-term UT1 for it when
`permissive_ut1` is true, and report that they did.

## Reference positioning, integrity, quantiles, and frames

- **RTKLIB positioning, ephemeris, geometry, and tides.** Split epochs
  (`SidereonRtklibEpoch`: `sidereon_rtklib_epoch_new`, `_from_civil`,
  `_checked_add_seconds`, `_seconds_since`), SP3 evaluation
  (`sidereon_sp3_position_rtklib`, `sidereon_sp3_transmit_state_rtklib`),
  single-frequency broadcast SPP (`sidereon_solve_rtklib`,
  `SidereonRtklibSppOptions`, `SidereonRtklibFaultExclusion`, and
  `SidereonRtklibSppSolution` accessors with `SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP`),
  azimuth/elevation and DOP (`sidereon_azimuth_elevation_rtklib`,
  `sidereon_try_azimuth_elevation_rtklib`, `sidereon_dop_rtklib`, and
  `sidereon_try_dop_rtklib`). The checked functions report undefined angles
  and geometry as typed DOP errors. `sidereon_ocean_tide_loading` uses
  HARDISP. Select `sidereon_ocean_tide_loading_arg2` for the eleven
  IERS constituents.
- **Relative positioning.** Start with `sidereon_relpos_options_default()`,
  disable dynamics, set the base ECEF position and select GLONASS ambiguity
  mode Off or On. Keep one `sidereon_rtklib_relpos_new` handle per baseline.
  Pass rover observations followed by base observations to
  `sidereon_rtklib_relpos_update`, each group ordered by
  `sidereon_rtklib_satellite_number`. Read the relative status, ratio and
  fixed state with `sidereon_rtklib_relpos_solution`. The update flag
  describes the rover fix alone. Release with `sidereon_rtklib_relpos_free`.
- **PPP measurement update.** `sidereon_ppp_filter_update` takes column-major
  covariance, design and noise matrices. It updates the float state and
  covariance in place and preserves both on failure.
- **Source time scales and split-epoch velocity.** Query the time scale of an
  ephemeris source with `sidereon_{broadcast,sp3_source,precise_interpolant,precise_artifact_source,sbas,ssr}_query_time_scale`
  and the RINEX SPP receive time scale with
  `sidereon_{broadcast,sp3}_rinex_spp_receive_time_scale`. RINEX receive epochs
  without a valid label in GPS time or the ephemeris time scale report
  `undefined_receive_time` under `SIDEREON_ENGINE_ERROR_FAMILY_RINEX_SPP`.
  Evaluate ECEF velocity at a split transmission epoch with
  `sidereon_{broadcast,sp3,precise_interpolant,precise_ephemeris_samples,precise_artifact_source,sbas,ssr}_velocity_selected_at_epoch_query`
  and `sidereon_broadcast_record_velocity_at_epoch_queries`.
- **Galileo corrections.** `sidereon_rinex_spp_options_v2_default()` selects
  NeQuick-G where the navigation product states GAL coefficients, and GPS
  Klobuchar otherwise. Set `galileo_ionosphere` to
  `SIDEREON_GALILEO_IONOSPHERE_MODEL_NEQUICK_G` or
  `SIDEREON_GALILEO_IONOSPHERE_MODEL_GPS_KLOBUCHAR` to state one for
  `sidereon_spp_inputs_from_rinex_obs_v2`, `sidereon_solve_spp_from_rinex_obs_v2`
  or `sidereon_spp_inputs_from_rtcm_msm`. With NeQuick-G stated, corrected
  Galileo measurements require GAL coefficients. `sidereon_rinex_spp_inputs_solve` retains the
  selected model for each epoch.
  NeQuick-G is exact by default. The solves ending in
  `_with_nequick_g_arithmetic` take `SIDEREON_NEQUICK_G_ARITHMETIC_FAST` for a
  fifth of the time (see `SidereonNequickGArithmetic` for its errors).
  Assembled inputs do not carry this choice.
- **UTC and TAI.** `sidereon_try_find_leap_seconds` returns TAI minus UTC from
  1960 onward. `sidereon_utc_to_tai_jd` and `sidereon_tai_to_utc_jd` preserve
  the order of the two date parts, including during a leap second.

  ```c
  double tai_minus_utc_s;
  double tai_jd[2];
  /* 2025-01-01 06:00 UTC as a two-part Julian date. */
  if (sidereon_try_find_leap_seconds(2460676.75, &tai_minus_utc_s) != SIDEREON_STATUS_OK ||
      sidereon_utc_to_tai_jd(2460676.5, 0.25, tai_jd) != SIDEREON_STATUS_OK) {
      return 1; /* before 1960, non-finite, or past the Julian date limit */
  }
  /* tai_minus_utc_s is 37.0; tai_jd[0] + tai_jd[1] is the TAI date. */
  ```
- **ARAIM solver selection and mode statuses.** `sidereon_araim_with_algorithm`
  and `sidereon_araim_detailed` accept `SidereonAraimAlgorithm` (`CONSERVATIVE`
  by default, `MAAST_AUTOMATIC`, or `ADD_FIRST_PASS`). The default two-pass
  WG-C Reference ADD v3.1 solver honors `max_fault_order`, while
  `MAAST_AUTOMATIC` derives the maximum fault order from event probabilities and
  the unmonitored-risk threshold (Milestone 3 Report Annex A). Effective range
  sigmas must lie in `[1e-30, 1e30]` m (`sigma_ura_m <= 1e30` m) with integrity
  and accuracy sigma ratios at most `1e15`, no accuracy sigma may exceed the
  integrity sigma of its satellite, biases must lie in `[0, 1e30]` m, fault
  priors `0` or in `[1e-100, 1)`, and allocation probabilities `0` where
  allowed (not both `phmi_vert` and `phmi_hor` zero; `phmi_total > 0`) or in
  `[1e-100, 1)`. Results are exact for the given doubles and rounded once: the
  levels of both two-pass algorithms up, all other numbers to the nearest double.
  `SidereonAraimDetailedResult` exposes the protection-level
  result, value equality (`sidereon_araim_result_equal`,
  `sidereon_araim_detailed_result_equal`), and per-mode `SidereonFaultModeStatus`
  values (`MONITORED`, `UNMONITORABLE`, `REMOVED_IN_ALLOCATION`).
- **Chi-square quantiles.** `sidereon_chi2_inv` and `sidereon_chi2_isf` use
  Cephes incomplete-gamma inverses with a compensated fallback for non-finite
  arithmetic. `sidereon_chi2_inv_accurate`,
  `sidereon_chi2_isf_accurate`, `sidereon_chi2_inv_cephes`, and
  `sidereon_chi2_isf_cephes` select compensated extreme-tail or Cephes
  incomplete-gamma quantiles explicitly.
- **Frames and Earth orientation.** Mean-of-date vector rotations use the
  EME2000 frame bias and IAU 2006 precession at split TT
  (`sidereon_frame_gcrs_to_mean_of_date_vector`,
  `sidereon_frame_mean_of_date_to_gcrs_vector`), Skyfield-convention
  topocentric conversion (`sidereon_frame_itrs_to_topocentric_skyfield`),
  IAU 2006 separate celestial/terrestrial rotations
  (`SidereonIau2006Rotation`: `sidereon_iau2006_rotation_new`, `_from_utc`,
  `_gcrs_to_cirs_matrix`, `_cirs_to_itrs_matrix`, `_to_itrs`, `_to_gcrs`,
  `_free`), and direct ITRF-to-GCRF metre position rotations
  (`sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_utc_mjd`,
  `sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_tdb_seconds`,
  and `sidereon_earth_orientation_itrf_to_gcrf_position_m`).

## Capabilities

- **Terrain and geodesy.** DTED and memory-mapped terrain horizon masks, direct
  DTED tile-list and directory-tree terrain store builders
  (`sidereon_mmap_terrain_from_dted_tile_list`,
  `sidereon_mmap_terrain_from_dted_tree`), GTX, NOAA and ISG geoid grids,
  checked vertical datum conversions, custom-ellipsoid geodesics, polygon area
  and perimeter, and ITRF2014 and ITRF2020 plate motion.
- **Navigation and time products.** SEM and YUMA GNSS almanacs, IGS ERP, IERS C04
  and finals tables, and IERS, IANA, NIST and USNO leap-second files. Use loaded
  Earth orientation tables in time and frame calculations. ISO 8601 / RFC 3339
  parsing and formatting (`sidereon_iso8601_*`, `sidereon_instant_*_iso8601*`),
  exact conversions of an instant from and to Unix counts, calendar fields, day of
  year, split Julian and Modified Julian Dates, GNSS weeks and J2000 seconds
  (`sidereon_instant_from_*`, `sidereon_instant_to_*`),
  scale-dependent GPS coordinate seconds/days and split Modified Julian Dates
  (`sidereon_gps_coord_*`, `sidereon_mjd_split_*`, `sidereon_instant_*mjd_split`),
  CCSDS 301.0-B-4 CDS and CUC binary time codecs (`sidereon_ccsds_cds_*`,
  `sidereon_ccsds_cuc_*`, `sidereon_instant_*_ccsds_*`), and split-TT time scales
  (`sidereon_timescales_from_tt_split`, `sidereon_timescales_from_tt_split_validated`).
  Broadcast records expose transmission-time availability, record selection,
  BeiDou signal settings (including B1C data/pilot, B2a data/pilot, and B2b I
  with typed missing-delay errors), and RINEX 4 BeiDou CNAV-1/2/3 and NavIC L1
  ephemeris reading, construction, writing, evaluation, and store selection
  (`sidereon_parse_rinex_nav_modern_records`,
  `sidereon_modern_broadcast_record_*`, `sidereon_encode_rinex_nav_v4_modern`,
  `sidereon_broadcast_ephemeris_from_modern_records`,
  `sidereon_broadcast_ephemeris_extend_modern_records`,
  `sidereon_broadcast_ephemeris_select_modern_record_at`,
  `sidereon_broadcast_ephemeris_select_modern_by_issue_at`,
  `sidereon_broadcast_group_delays_try_beidou_code_delay_m`). Batch observable predictions support media corrections
  across SP3, broadcast, and `SidereonEphemerisSourceRef` sources
  (`sidereon_sp3_observables_batch_with_media`,
  `sidereon_broadcast_observables_batch_with_media`,
  `sidereon_ephemeris_source_observables_batch`,
  `sidereon_ephemeris_source_observables_batch_with_media`,
  `sidereon_sp3_emission_media_batch_at_j2000_s_v2`,
  `sidereon_broadcast_emission_media_batch_at_j2000_s_v2`), and IONEX and
  troposphere delays accept full-precision `SidereonRtklibEpoch` epochs
  (`sidereon_tropo_*_at_rtklib_epoch`, `sidereon_ionex_slant_delay*_at_rtklib_epoch`),
  explicit receiver heights on single-query and batch IONEX calls
  (`sidereon_ionex_slant_delay*_v2`), altitude-scaled ZWD zenith and ECEF slant
  troposphere models (`sidereon_tropo_zenith_delay_with_options`,
  `sidereon_tropo_zwd_zenith_wet_delay`, `sidereon_tropo_zwd_delay_xyz`), and
  split-Julian-date VMF1 mapping factors
  (`sidereon_tropo_mapping_factors_with_options`,
  `sidereon_tropo_mapping_factors_checked_with_options`).
- **Events and optimization.** Full-precision satellite pass searches, instant
  look angles, and UTC pass-epoch conversion (`sidereon_tle_find_exact_passes*`,
  `sidereon_tle_batch_find_exact_passes`, `sidereon_satellite_constellation_exact_passes`,
  `sidereon_tle_look_angle*_at_instant*`, `sidereon_pass_instant_to_utc_epoch`),
  TEME-to-GCRS rotation and covariance helpers (`sidereon_frame_teme_to_gcrs_matrix`,
  `sidereon_tca_teme_to_gcrs_position_covariance`), per-side default covariance
  and RTN acceleration process-noise TCA options (`SidereonTcaPcOptionsV2`,
  `sidereon_tca_collision_probability_v2`,
  `sidereon_find_tca_conjunctions_from_tles_v2`,
  `sidereon_screen_tca_conjunctions_from_tle_catalog_v2`,
  `SidereonTcaPropagatedCovariancePcOptionsV2`,
  `sidereon_find_tca_conjunctions_with_propagated_covariance_from_tles_v2`),
  all-pairs catalog screening
  for close approaches, split-Julian-date TT and TDB almanac events, bounded and
  nonnegative linear fits, dense quadratic programs, and configurable
  trust-region solves.
- **Planetary and lunar body-fixed frames.** IAU WGCCRE 2015 rotational models
  for 61 bodies (`sidereon_iau_body_*`, `sidereon_iau_orientation*`), NAIF
  binary PCK (`DAF/PCK` Types 2, 3, and 20 in little- and big-endian byte
  orders with multi-kernel precedence via `sidereon_binary_pck_*`), JPL DE421
  and DE440 lunar PA/ME frames (`sidereon_moon_*`), frame-tagged positions and
  states (`SidereonBodyFixedFrame`, `SidereonBodyFixedPositionKm`,
  `SidereonBodyFixedStateKm`, `SidereonBodyOrientation`), spherical and triaxial
  ellipsoids (`sidereon_body_ellipsoid_*`), planetocentric and planetographic
  coordinates with East/West longitude sense (`sidereon_planetocentric_*`,
  `sidereon_planetographic_*`), sub-observer points
  (`sidereon_sub_observer_point_on_body`), surface illumination angles
  (`sidereon_surface_illumination_angles`), and body-surface observers with
  light time, gravitational deflection, stellar aberration, and speed limit
  enforcement (`sidereon_body_surface_observer_*`,
  `sidereon_observe_from_body_surface_*`).

- **Orbit propagation.** SGP4 from TLE/OMM, numerical state propagation with a
  composable force model (spherical-harmonic geopotential to selectable degree
  and order, Sun/Moon third-body, solar radiation pressure, relativistic
  correction, atmospheric drag with per-epoch space-weather tables and explicit
  policies via `sidereon_space_weather_table_with_policy`,
  `sidereon_space_weather_table_policy`, and
  `sidereon_sourced_drag_force_new_with_policy`) and orbital decay estimation
  (`sidereon_estimate_decay_with_space_weather_table_and_policy`,
  `sidereon_estimate_decay_with_source_policy_and_context`) with a post-decay
  validity latch, Kepler two-body propagation, batch and
  constellation propagation, pass prediction, look angles, ground tracks,
  coverage grids, and batch least-squares orbit fitting against precise
  ephemerides (including terrestrial-frame SP3 through the Earth-orientation
  chain, configurable geometry-quality thresholds via
  `SidereonOrbitFitOptionsV3`, `sidereon_orbit_fit_options_v3_init`,
  `sidereon_orbit_fit_options_v3_trust_region`, and `sidereon_fit_*_v3`) with a
  per-satellite residual ledger.
- **GNSS positioning.** Single-point positioning (SPP) with V3 input bundles
  across batch SPP (`sidereon_solve_spp_batch_serial_v3`,
  `sidereon_solve_spp_batch_parallel_v3`, `SidereonSppBatchInputV3`,
  `sidereon_spp_batch_input_v3_init`, `sidereon_solve_spp_batch_v3_serial`),
  exact-epoch SPP
  (`sidereon_solve_spp_v3_at_exact_epoch`), DGNSS
  (`sidereon_dgnss_position_solve_v3`), Doppler velocity
  (`sidereon_solve_spp_with_doppler_velocity_v3`,
  `sidereon_solve_broadcast_with_doppler_velocity_v3`), and static positioning
  (`SidereonStaticPositionEpochV3`, `sidereon_solve_static_position_sp3_v3`,
  `sidereon_solve_static_position_broadcast_v3`) with covariance, leave-one-out
  redundancy diagnostics, and robust weighting, RINEX NAV/OBS path loaders with
  RINEX and RTCM observation to SPP assembly and solve helpers including
  per-constellation signal-priority overrides and satellite filtering
  (`SidereonRinexSppOptionsV3`, `sidereon_spp_inputs_from_rinex_obs_v3`,
  `sidereon_solve_spp_from_rinex_obs_v3`,
  `sidereon_spp_inputs_from_rinex_obs_with_source_v3`,
  `sidereon_solve_spp_from_rinex_obs_with_source_v3`,
  `sidereon_rinex_spp_inputs_epoch_inputs_v3`,
  `sidereon_spp_inputs_from_rtcm_msm_v2`), RTK float and fixed
  (static, kinematic, and moving baseline), PPP float and fixed, static PPP
  temporal-correlation covariance with calibrated day-length bounds, optional
  elevation cutoff, optional tropospheric-gradient estimation, DGNSS, velocity
  solving, RAIM / FDE fault detection and exclusion, Huber reweighting, and DOP.
- **C parity routes.** The public C ABI includes covariance-6 construction,
  validation, unit conversion, PSD interpolation, and ECI/RTN transforms;
  calendar day/second helpers; RINEX signal frequency, wavelength, and default
  ionosphere-free-pair policy; and GPS LNAV TOW, subframe, parity, and validity
  helpers. It also exposes full broadcast records, GLONASS state vectors and
  frequency channels, RINEX NAV header values and lenient/raw diagnostics,
  RINEX clock series, SBAS text-log blocks, and single- and dual-frequency
  RINEX RTK arcs with query/fill accessors. DTED tile lists can be converted to
  or written as deterministic memory-mappable stores.
- **Integrity and error bounds.** Multi-constellation ARAIM protection levels,
  SBAS protection levels (DO-229), per-observation reliability (minimal
  detectable bias, internal and external), observability classification of
  every solution (rank, redundancy, conditioning), and covariance-derived
  error metrics (CEP, R95, SEP, error ellipse) that report wide or flagged
  bounds for weak geometry rather than fabricated confidence.
  For C callers, direct post-solve integrity entry points are `sidereon_raim`
  for residual fault detection and `sidereon_araim` for HPL/VPL protection
  levels.
- **Timing, estimation, and geodesy.** Allan-family clock stability with
  power-law noise identification (IEEE 1139), scalar Kalman and alpha-beta
  trackers with innovation gating, NIS/MAD/EWMA helpers, and CFAR thresholds,
  source localization (ToA/TDOA) of one event (`sidereon_locate_source`) or of
  many with one sensor array (`sidereon_locate_source_batch`), station velocity
  (MIDAS) with trajectory fitting, step detection, and network motion fields, repeating-geometry (sidereal)
  filtering, geodesic direct and inverse problems (Karney), an epoch-aware
  terrestrial frame catalog (ITRF/ETRF Helmert sets), and EGM2008 geoid grids
  alongside EGM96. `sidereon_geodesic_direct_detailed` and
  `sidereon_geodesic_inverse_detailed` also return auxiliary arc, reduced
  length and geodesic scales in both directions.
- **GNSS corrections and biases.** SBAS message decode and corrected solving,
  SSR orbit / clock / bias corrections from RTCM SSR or Galileo HAS, RTCM 3
  broadcast ephemeris decode for GPS (1019), GLONASS (1020), Galileo
  (1045/1046), BeiDou (1042), and QZSS (1044), each real-data validated,
  RTCM 1020 conversion to a GLONASS broadcast record, Bias-SINEX DCB and
  OSB products, and DGNSS pseudorange corrections.
- **GNSS measurements.** Carrier-phase combinations (wide-lane, narrow-lane,
  Melbourne-Wubbena, ionosphere-free), cycle-slip detection, carrier smoothing,
  Doppler, and C/A-code generation, correlation, and acquisition search.
- **Ephemeris and time.** Broadcast ephemeris with fallback selection, GPS LNAV
  and CNAV broadcast ephemeris fitting and quantization
  (`sidereon_fit_broadcast_ephemeris`, `sidereon_quantize_broadcast_record`),
  SP3 precise products, JPL SPK (DAF/.bsp) sampling (Types 1, 2, 3, 5, 8, 9,
  12–15, 17–19, and 21 in both little- and big-endian byte orders), one polymorphic
  `SidereonEphemerisSourceRef` sampling and optional-clock contract across
  broadcast, precise, SBAS-corrected, and SSR-corrected sources, prediction
  quality and continuity over receiver grids (`sidereon_prediction_quality_*`),
  solving with precise-to-broadcast fallback and staleness reporting, with
  models, validation limits and separate broadcast inputs
  (`sidereon_solve_with_fallback_v2`),
  scale-aware time conversions, and Earth-orientation handling.
- **Satellite metadata and dated catalogs.** IGS satellite metadata SINEX
  parsing and dated SVN/PRN/block/mass/CoM/eccentricity/power queries
  (`sidereon_satellite_metadata_*`), plus dated constellation catalog
  construction and overlay (`sidereon_constellation_from_sat_metadata_at`,
  `sidereon_constellation_merge_sat_metadata_at`).
- **Orbital mechanics.** Classical, equinoctial, and modified-equinoctial
  element conversions, anomaly conversions, Lambert transfer solutions, initial
  orbit determination (Gauss, Gibbs, Herrick-Gibbs) — each result the
  double nearest to the exact one, compared with Orekit and high-precision
  arithmetic —
  and relative motion in RSW / RTN / RIC / LVLH frames with closed-form
  Hill / Clohessy-Wiltshire propagation.
- **Geometry and events.** Coordinate-frame transforms and geocentric NEU basis
  helpers, geometry observability classification
  (`sidereon_geometry_quality_classify`), look angles, ground tracks (including
  `sidereon_tle_batch_ground_tracks`, `sidereon_tle_batch_look_angles`, and
  `sidereon_satellite_constellation_*`), eclipse seasons, shadow passes, and
  GNSS yaw-turn seasons (`sidereon_eclipse_seasons*`,
  `sidereon_eclipse_season_*`), satellite maneuver, clock-jump, and broadcast
  outage detection with event-free arcs and post-event broadcast seeding
  (`sidereon_sp3_orbit_events`, `SidereonGapFitOptionsV2`,
  `SidereonSp3OrbitEventOptionsV2`, `sidereon_gap_fit_options_v2_default`,
  `sidereon_sp3_orbit_event_options_v2_default`, `sidereon_sp3_orbit_events_v2`,
  `sidereon_sp3_orbit_events_v3`,
  `sidereon_sp3_clock_events`,
  `sidereon_clock_series_jumps`, `sidereon_broadcast_events`,
  `sidereon_satellite_event_report_*`, `sidereon_satellite_timeline_*`,
  `sidereon_post_event_broadcast_seed`), conjunction screening with collision
  probability, integrity and error-ellipse helpers (`sidereon_integrity_*`),
  named kernel tolerances (`sidereon_tolerances`), and angular measures:
  separation, position angle, phase angle, beta angle, parallactic angle.
- **Observation and almanac.** Astrometric and apparent places (RA/Dec,
  azimuth/elevation with optional refraction, aberration, and light deflection)
  for the Sun, Moon, and any SPK body, sub-solar and sub-observer points, Moon
  rise/set and transit finding, satellite visual magnitude, and almanac events:
  seasons, moon phases, meridian transits, lunar and solar eclipses, and
  planetary events.
- **Atmosphere.** Klobuchar and Galileo NeQuick-G (European Commission Issue
  1.2) ionosphere, IONEX maps, troposphere delay models (Saastamoinen, Niell,
  VMF1, altitude-scaled ZWD), and NRLMSISE-00 neutral-atmosphere density
  (`sidereon_atmosphere_nrlmsise00`: `doy` in `1..=366`, `alt_km` in
  `[0, 1000]` km, `lat_deg` in `[-90, 90]` deg, finite nonnegative solar flux,
  daily `ap`, and 7-element `ap_array` magnetic history when `has_ap_array` is
  set).
- **Terrain and geoid.** DTED elevation lookup on tiles you supply, batch
  queries, memory-mappable terrain stores, EGM96 and EGM2008 geoid grids,
  PROJ-compatible EGM96 GTX interpolation with explicit fused/separate
  arithmetic and typed coordinate errors, typed terrain/geoid labels, and
  orthometric / ellipsoidal height conversion.
- **RF.** Link-budget computation.
- **GNSS/INS fusion.** Strapdown mechanization with an error-state EKF (UKF
  option), loose and tight coupling, IGG-III loose updates, an RTS smoother,
  a serializable filter state, and field mode (zero-velocity and
  zero-angular-rate updates, non-holonomic constraints, per-fix-status
  weighting, IMU-to-body mounting matrix), all off by default.
- **Reference-station static solve.** Rover and reference observations in, one
  station coordinate with covariance and typed per-mode errors out.
- **Scenario simulation.** Deterministic synthetic observables and a
  ground-truth error ledger from a versioned scenario; identical bytes for the
  same scenario and seed.
- **Signal analysis.** Canonical `sidereon_signal_*` helpers for closed-form
  BPSK/BOC spectra, spectral separation coefficients, DLL jitter, and multipath
  error envelopes against published constants.
- **Formats.** Parsing and serialization for TLE/OMM, CCSDS (OEM/OPM/CDM/TDM),
  RINEX (observation, navigation, clock), CRINEX, SP3, IONEX, ANTEX,
  Bias-SINEX, RTCM 3, and SBAS messages. OMM KVN and XML writers require complete
  CCSDS mandatory fields; `sidereon_omm_to_kvn_lenient` and
  `sidereon_omm_to_xml_lenient` write partial messages.
- **Constellation sources.** `sidereon_celestrak_gp_source_entry` and
  `sidereon_navcen_source_entry` return source metadata. CelesTrak URL builders
  accept group, catalog-number, international-designator, name, and special
  selectors and the eight GP formats; `sidereon_navcen_constellation_url`
  returns the NAVCEN page. The binding performs no network fetches.
  `sidereon_parse_celestrak_gp_response` retains accepted and rejected records.
  Query their metadata as JSON, copy their exact raw bytes with explicit lengths,
  and obtain native TLEs, OMMs, or SGP4 element sets through the record accessors.
  `sidereon_celestrak_gp_record_tle` takes the same operation mode and checksum
  policy as the TLE loader. Record accessors select a response, then the accepted
  or rejected list, then an index. Free a response with
  `sidereon_celestrak_gp_response_free`. Catalog and record refusals retain their
  typed details through the engine-error API.

Every result is exactly what the engine computes; the binding adds no modeling
of its own, and no data acquisition either: every product it consumes (orbit
files, bias products, ionosphere maps, terrain tiles) arrives as a buffer or
file you supply.

## How it's validated

`bindings/c/tests/run_smoke.sh` builds the library, regenerates the header with
cbindgen 0.29.4, compiles a suite of C programs against it, and runs them on
committed reference fixtures, asserting the binding reproduces the engine's
reference numbers bit-exact. CI also runs
`bindings/c/tests/run_ci_smoke.sh` on Linux and macOS; that network-free gate
checks the committed header byte-for-byte and executes the focused
data-distribution, exact-SP3, RINEX observation-QC, covariance/policy, RINEX
NAV/clock/SBAS, and RINEX RTK/DTED ABI programs. The last three use only
committed fixtures: `fixed_policy_smoke` takes no arguments,
`rinex_nav_clock_smoke` takes the committed NAV and clock paths, and
`rinex_rtk_dted_smoke` takes the committed SP3, WTZR/WTZZ observation paths,
and DTED tile directory.

## Other interfaces

sidereon is one validated engine with first-class interfaces in several
languages, all returning the same numbers:

- Engine / core: [github.com/neilberkman/sidereon](https://github.com/neilberkman/sidereon)
- Python: [sidereon-python](https://github.com/neilberkman/sidereon-python)
- Go: [sidereon-go](https://github.com/neilberkman/sidereon-go)
- Elixir: [sidereon-ex](https://github.com/neilberkman/sidereon-ex)
- WebAssembly: [sidereon-wasm](https://github.com/neilberkman/sidereon-wasm)

See the live demo and docs at [sidereon.dev](https://sidereon.dev).

## License

MIT. See [LICENSE](LICENSE).
