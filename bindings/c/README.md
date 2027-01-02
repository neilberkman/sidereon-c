# sidereon (C)

Version 4.19.0 uses the published `sidereon` and `sidereon-core` 4.19.0 releases.

A C-ABI binding over the Sidereon GNSS positioning engine. It is a thin interface
in the C idiom: opaque handles, integer status codes, and caller-allocated output
buffers. It adds no modeling of its own, so a solve returns exactly the numbers
the `sidereon-core` engine produces.

## Build

From the repository root, `python3 install.py --prefix "$HOME/.local"`
builds the release libraries and installs them with the header, pkg-config
and CMake files. Link the archive with `pkg-config --cflags --libs sidereon-static`.
The default includes all functions. For a
[smaller shared library](../../README.md#smaller-builds-by-subject), add
`--subjects orbits`, `--subjects positioning` or `--subjects orbits,positioning`.
See the [build and link instructions](../../README.md#build).

For a local build, `cargo build --release` writes both libraries to the
workspace's `target/release` directory. Regenerate the committed header
only after changing the C API. From `bindings/c` run

    cargo install --locked cbindgen --version 0.29.4
    cbindgen --config cbindgen.toml --crate sidereon-c --output include/sidereon.h

## Example

Parse an SP3 byte buffer, run a single-point positioning solve, and read the
position into a caller buffer. Every fallible call returns `SIDEREON_STATUS_OK` on
success; on any other value, `sidereon_last_error_message` gives the reason.

```c
#include <stdio.h>
#include "sidereon.h"

/* sp3_bytes / sp3_len: the contents of an SP3 file you have read into memory. */
SidereonSp3 *sp3 = NULL;
if (sidereon_sp3_load(sp3_bytes, sp3_len, &sp3) != SIDEREON_STATUS_OK) {
    char msg[256];
    sidereon_last_error_message(msg, sizeof(msg));
    fprintf(stderr, "load failed: %s\n", msg);
    return 1;
}

SidereonObservation obs[] = {
    { "G01", 21000123.4 },
    { "G08", 22517889.1 },
    /* ...more satellites... */
};

SidereonSppInputs in = {
    .observations = obs,
    .observation_count = sizeof(obs) / sizeof(obs[0]),
    .t_rx_j2000_s = /* receiver time, seconds past J2000 */ 0.0,
    .t_rx_second_of_day_s = /* second of day */ 0.0,
    .day_of_year = /* 1-based, fractional allowed */ 1.0,
    .initial_guess = { 0.0, 0.0, 0.0, 0.0 },  /* [x_m, y_m, z_m, clock_state] */
    .ionosphere = false,
    .troposphere = false,
    .with_geodetic = true,
};

SidereonSppSolution *sol = NULL;
if (sidereon_solve_spp(sp3, &in, &sol) != SIDEREON_STATUS_OK) {
    sidereon_sp3_free(sp3);
    return 1;
}

double xyz[3];
sidereon_spp_solution_position(sol, xyz, 3);
printf("position = [%.6f, %.6f, %.6f] m\n", xyz[0], xyz[1], xyz[2]);
double rx_clock_s = 0.0;
sidereon_spp_solution_rx_clock_s(sol, &rx_clock_s);
printf("rx_clock_s = %.9e\n", rx_clock_s);

sidereon_spp_solution_free(sol);
sidereon_sp3_free(sp3);
```

Compile and link against the header and shared library (`$LIBDIR` is the
workspace `target/release` directory reported by `cargo metadata`):

    cc -std=c11 -I include my_program.c \
        -L "$LIBDIR" -lsidereon \
        -Wl,-rpath,"$LIBDIR" -lm -o my_program

Reader functions copy into memory the caller owns: `sidereon_sp3_epoch_count`
and `sidereon_spp_solution_rx_clock_s` write scalars, `sidereon_spp_solution_position`
writes >= 3 doubles, `_residuals` supports `(NULL, 0)` size queries with
`out_required` and copies only when the buffer is large enough, and `_dop` writes
a `SidereonDop` of geometry scalars. Free every handle with its `_free`
function. See `include/sidereon.h` for the full surface and per-function safety
notes.

## Options that a call does not read

A stated field that the chosen mode does not read is refused with
`SIDEREON_STATUS_INVALID_ARGUMENT`, and the message names the field: for example
surface weather with the RTKLIB troposphere model, or the scale of a loss with the
linear loss. A field counts as stated when a flag says so, or when it is neither 0
nor the default. C cannot tell a flag that was set to false from one that was left
out, so the data of a correction that is switched off are accepted. Values beside a
`has_` flag that is false are not looked at.

## Lists that can be left out

NULL with a count of 0 leaves an optional list out: no filter, the default signals,
or no weights. A stated list has at least one entry. A pointer that is not NULL with
a count of 0 is refused with `SIDEREON_STATUS_INVALID_ARGUMENT`, so an empty list
that a program computed is not taken as "all". This holds for the systems of an SP3
merge and of the visibility functions, the signal pairs of the RINEX RTK arcs, and
the weights of a static solve and of a TLE fit. The header says so at each field.

A list of satellites that a flag or a kind switches on is refused in the same way when
its count is 0: `satellites` of `SidereonRinexSppOptionsV3` with `satellites_enabled`,
and of a `SidereonSatelliteSelection` for the event searches.

## Public parity routes

### CCSDS TDM

`sidereon_tdm_parse_kvn` and `sidereon_tdm_to_kvn` remain the strict convenience
routes. `sidereon_tdm_parse_kvn_with_policy` returns the parsed handle and an
owned `SidereonTdmWarnings`; `sidereon_tdm_to_kvn_with_policy` returns text and
an owned `SidereonTdmDepartures`. Start from
`sidereon_tdm_policy_strict`/`_lenient` or the corresponding write-policy
presets (including `_default`) and change individual validated `uint32_t`
fields using `SIDEREON_TDM_LENIENCY_STRICT` or `_FORGIVE`. Warning and departure detail is
lossless UTF-8 JSON copied with the normal two-call buffer convention.

Parsed messages expose their header, every raw header/metadata field, positioned
header/metadata/data comment, participant, path, and data record. New text is
never stored in fixed arrays: mutation inputs use `SidereonTdmText` pointer/length
views, while header, comment, field and record text accessors use the two-call
buffer convention. This includes unknown unit and observable labels. The legacy
`SidereonTdmDataRecord` layout is unchanged.
`sidereon_tdm_create`, `sidereon_tdm_append_segment`, raw header replacement,
atomic policy-aware metadata replacement, whole data-section replacement, and
record insertion/removal provide the mutable surface. Record removal returns
only status; read any record and its lossless text before removing it. All parsing, formatting,
and metadata validation is delegated to the engine. Release TDM, warning, and
departure handles with their matching `_free` functions.
`sidereon_tdm_equal` compares two complete opaque messages by the engine's
`Tdm` value equality; plain TDM value structs compare field by field.

TDM failures use `SIDEREON_ENGINE_ERROR_FAMILY_TDM`. The Schema 1 error node
includes `operation_class` with `parse`, `write`, or `validation`, corresponding
to the distinct failure contexts exposed by higher-level bindings.

The generated header exposes the fixed-value and policy helpers directly:
`sidereon_covariance6_*` covers construction, validation, unit conversion, PSD
interpolation, and ECI/RTN transforms; `sidereon_second_of_day`,
`sidereon_day_of_year`, and `sidereon_data_day_of_year` cover the calendar
conventions; `sidereon_rinex_band_*`, `sidereon_rinex_observation_*`, and
`sidereon_default_iono_free_pair` apply the signal policy; and
`sidereon_lnav_tow`, `sidereon_lnav_subframe_id`,
`sidereon_lnav_parity`, and `sidereon_lnav_parity_valid` expose the LNAV bit
helpers.

RINEX NAV and broadcast routes include full records, representable GLONASS state
vectors and frequency channels, ionosphere and leap-second header values,
lenient skipped block diagnostics, raw record lists, and NAV encoding. The
standalone GLONASS parser reads every slot token `R01`..`R99`, the extended
slots `R28` and up included, and separately exposes the raw satellite tokens of
records whose token names no satellite (such as `R00`) through its handle's
skipped-record count/item accessors; a successful parse therefore does not
imply that every input GLONASS record was read. RINEX clock routes
read, edit and write the lossless clock model described below; SBAS EMS and RTKLIB
text-log routes expose timestamped blocks and their payload bytes. RINEX RTK builders
provide single- and dual-frequency arcs with epoch metadata and observation,
position, wavelength, offset, and sort-key query/fill accessors. DTED tile-list
routes convert caller-supplied tiles to deterministic memory-mappable bytes or
write the same bytes to a path.

RTK arc solvers also provide additive `*_v2` input rows for exact prediction
epochs; dual-frequency rows additionally accept exact gap epochs. Each exact
epoch is supplied by a live `SidereonExactEpoch` handle for the duration of the
call. A set presence flag with a NULL handle is refused; a cleared flag means
the exact value is explicitly absent. Legacy rows and solver symbols retain
their original layouts and f64-only timing behavior.

Numerical state and covariance propagation provide additive
`*_with_tide_system` entrypoints. Their `gravity_tide_system` argument is a
checked `uint32_t`: `SIDEREON_GRAVITY_TIDE_SYSTEM_TIDE_FREE` (0),
`SIDEREON_GRAVITY_TIDE_SYSTEM_ZERO_TIDE` (1), or
`SIDEREON_GRAVITY_TIDE_SYSTEM_MEAN_TIDE` (2). Unknown values return
`SIDEREON_STATUS_INVALID_ARGUMENT`; the original propagation functions retain
their TideFree behavior. The selected system is applied to zonal gravity
coefficients and solid-Earth tide gravity in composite models. The
constants-aware station displacement function is exposed as
`sidereon_solid_earth_tide_with_constants`; the original
`sidereon_solid_earth_tide`, `sidereon_solid_earth_pole_tide`, and
`sidereon_ocean_tide_loading` names remain available.

Handles returned by these routes are owned by the caller. Release
`SidereonBroadcastEphemeris` with `sidereon_broadcast_ephemeris_free`,
`SidereonRinexNavParse` with `sidereon_nav_parse_free`,
`SidereonRinexNavRecords` with `sidereon_rinex_nav_records_free`,
`SidereonRinexGlonassRecords` with `sidereon_rinex_glonass_records_free`,
`SidereonRinexClock` with `sidereon_rinex_clock_free`, `SidereonClockSeries`
with `sidereon_rinex_clock_series_free`, `SidereonClockHeaderRecords` with
`sidereon_clock_header_records_free`, `SidereonClockRecords` with
`sidereon_clock_records_free`, `SidereonRinexClockResult` with
`sidereon_rinex_clock_result_free`, `SidereonBlqBlocks` with
`sidereon_blq_blocks_free`, `SidereonBlqResult` with
`sidereon_blq_result_free`, `SidereonSbasLogBlocks` with
`sidereon_sbas_log_blocks_free`, `SidereonRtkRinexArc` with
`sidereon_rtk_rinex_arc_free`, and `SidereonRtkRinexDualFrequencyArc` with
`sidereon_rtk_rinex_dual_frequency_arc_free`. Passing NULL to a free function
is a no-op. The handles and borrowed pointers must not be used after their
matching handle is freed.

Variable-length query/fill accessors use the shared caller-buffer convention:
call with a NULL buffer and length 0 to receive the required element count in
`out_required`, allocate caller-owned storage, and call again. A short buffer
returns `SIDEREON_STATUS_INVALID_ARGUMENT`, writes zero elements, and reports
the required count. The generated header documents the exact contract for each
route, including byte-oriented accessors.

Text that belongs to a typed record, such as the label or reason of a bias
notice or the path and message of a terrain error, is read with its own byte
accessor under the same convention: the call takes the record's index or
family plus the text part, and reports the byte count in `out_written` and
`out_required`. `sidereon_bias_set_notice` fills the typed fields of one
notice and `sidereon_bias_set_notice_text` copies its keyword, label, block
name, version, reason or other text part (`SidereonBiasNoticeText`). After a
DTED or terrain failure, `sidereon_last_terrain_error_text` copies the path,
message, reason or remediation of the last error of the family named
(`SidereonTerrainErrorFamily`, `SidereonTerrainErrorText`).

For exact acquired products, construct an owned request with
`sidereon_sp3_exact_request_new` or
`sidereon_sp3_exact_request_from_identity`, then call
`sidereon_sp3_load_exact`. Success reports whether the regular epoch grid uses
the half-open or inclusive boundary representation. Header/identity, cadence,
span, structure, and grid mismatches fail without returning an SP3 handle. The
legacy `sidereon_sp3_load` remains the permissive general parser; use
`sidereon_sp3_declared_epoch_count` and
`sidereon_sp3_declared_start_j2000_seconds` to inspect its line-1 evidence.

SP3 products, samples and stored interpolants use eleven-node orbit
interpolation. A complete stencil may span a gap in the product epoch
axis. For individual satellite arcs, intervals exceeding
`gap_threshold_factor` times the nominal spacing split the arc. A query
inside such a gap must be within one nominal spacing of an edge.
Parsed SP3 products, rebuilt samples and their cached and mapped
interpolants use linear clocks. A missing clock at either end of the
selected interval gives no clock. Rebuilt samples reproduce a parsed
product's interpolation when they retain the contributing positions,
clocks and epochs. The epoch of a `SidereonPreciseEphemerisSample` or
`SidereonPreciseEphemerisAccuracySample` is the exact value of its double,
as a query epoch is, split at the civil midnight that opens its day. It
keeps a product's epoch when the double holds that second exactly, as it
holds every whole second; `SidereonPreciseEphemerisSampleV2` rows carry
the split itself. Clock-only records and epochs without positions can
affect the result when the samples omit them. Stores use version 3, or
version 6 for UTC and GLONASS. Version 1 and 2 stores use cubic clock splines.

Set the factor with `sidereon_sp3_load_with_gap_threshold_factor` or
`sidereon_sp3_load_exact_with_gap_threshold_factor` and read it with
`sidereon_sp3_gap_threshold_factor`. Nonpositive values select the default
of 1.5. Positive values must be finite and greater than 1.0. The same
policy applies to the `_with_gap_threshold_factor` variants of continuity
checks and sample constructors. Inspect a stored factor with
`sidereon_precise_interpolant_artifact_gap_threshold_factor`.

The data catalog also exposes `sidereon_data_product_solution_class`,
`sidereon_data_default_sample_for_date`, `sidereon_data_supported_samples`, and
`sidereon_data_sp3_content_start_convention`. The content-start query returns a
typed convention plus the signed seconds added to the filename epoch, validates
the issues of centers with issue times strictly, and is the same catalog fact inherited by exact
requests built from identities. The supported-samples query uses the standard
`(NULL, 0)` size query followed by a caller-allocated array of
`SidereonProductSample` records; its exact count and null-terminated tokens
report all cataloged cadences for the selected date and issue. Product
constructors enforce that same set. Historical IGS final CDDIS locations
report Unix `.Z` compression through the appended
`SIDEREON_ARCHIVE_COMPRESSION_UNIX_COMPRESS` value; prior enum values are
unchanged. Historical direct-BKG layout is not modeled and is rejected rather
than guessed. Catalog derivation fails before the evidenced ESA-final
SP3/clock, GFZ-rapid SP3/clock, IGS-ultra, CODE-ultra, ESA-ultra, and GFZ-ultra
starts. It preserves the historical GFZ-ultra cadence change and ESA-ultra
issue-level transition, and rejects unmodeled pre-week-2238 CDDIS long-name
SP3/IONEX locations while retaining the separately modeled legacy IGS final
`.sp3.Z` family. ESA `ESA0MGNFIN` final SP3 remains direct-only rather than
being substituted with another CDDIS product.

## Writers that refuse lossy output

`sidereon_sp3_to_sp3_text`, `sidereon_rinex_obs_to_rinex_text` and
`sidereon_antex_encode` return text only when reading it back gives the product
itself. A product holding something the format cannot state exactly is refused
with `SIDEREON_STATUS_INVALID_ARGUMENT` and the engine's text in the
thread-local message; a refusal reports a required length of zero and writes
nothing, so it never reads as a successful empty file. For SP3 that covers a
value its column would read back as a different number or as an absence
sentinel, a field wider than its columns, an epoch no record restates exactly,
and a header that disagrees with the records. For RINEX observations it covers
an epoch flag wider than its field, an observation or cycle-slip epoch with no
time, picoseconds below version 4.02, and a version 2 product holding what
version 2 cannot say, such as `SYS / SCALE FACTOR` records. For ANTEX it covers
field overflow, precision loss, validity seconds no `F13.7` form with a decimal
point states, sample coordinates the grid cannot reconstruct, and public
antenna fields that disagree with the retained validity intervals. For SP3 it
also covers a header satellite with no `01`..`99` token that reads back as
itself, which only an identifier built without the constructor can hold
(`SIDEREON_SP3_WRITE_ERROR_KIND_SATELLITE_NOT_REPRESENTABLE`, with the satellite
in `sat_id`).

Each writer also has a route that returns the refusal typed, in an owned result
the caller releases:

| Writer | Result route | Result type, release |
| --- | --- | --- |
| SP3 | `sidereon_sp3_to_sp3_text_result`, `sidereon_sp3_to_sp3_text_with_rounding_result`, `sidereon_sp3_to_sp3_text_with_accuracy_rounding_result` | `SidereonSp3WriteResult`, `sidereon_sp3_write_result_free` |
| RINEX observation | `sidereon_rinex_obs_to_rinex_text_result` | `SidereonRinexObsWriteResult`, `sidereon_rinex_obs_write_result_free` |
| ANTEX | `sidereon_antex_encode_result` | `SidereonAntexResult`, `sidereon_antex_result_free` |
| RINEX clock | `sidereon_rinex_clock_to_text_result` | `SidereonRinexClockResult`, `sidereon_rinex_clock_result_free` |
| BLQ | `sidereon_blq_blocks_to_text_result`, `sidereon_blq_block_to_text_result` | `SidereonBlqResult`, `sidereon_blq_result_free` |

The route returns `SIDEREON_STATUS_OK` for any well-formed call. `_get_outcome`
copies the fixed-width outcome: `is_ok`, the status the refusal maps to, and the
typed error. `SidereonSp3WriteError` names every `Sp3WriteError` variant through
`SidereonSp3WriteErrorKind` and carries the variant's satellite, epoch index,
columns, decimals, counts, time scales and numbers, each behind a present flag
with NaN for an absent number; the field name and the text value are copied
with `sidereon_sp3_write_result_get_field` and `_get_text_value`.
`sidereon_sp3_to_sp3_text_with_rounding_result` is the opt-in counterpart. It
quantizes a copy of the product to SP3 record columns and returns the same
typed write outcome. On success,
`sidereon_sp3_write_result_get_rounding_report` provides the maximum absolute
change per position, velocity, clock, and clock-rate component in SI units;
the input handle is unchanged. A refused rounded write retains its typed error
and has no rounding report. The committed public header is updated alongside
the Rust ABI source; CI's cbindgen comparison remains the generator check.
`sidereon_sp3_to_sp3_text_with_accuracy_rounding_result` takes the required
`SIDEREON_SP3_ACCURACY_ROUNDING_POLICY_CONSERVATIVE` policy and conservatively
quantizes decoded position, velocity, clock, and clock-rate accuracy sigmas.
Unknown numeric policies are rejected. The new
`sidereon_sp3_write_result_get_accuracy_rounding_report` getter returns the
eight SI sigma increases separately; the existing record-value report and its
getter retain their layout and behavior.
`SidereonRinexObsWriteError` does the same for `RinexObsWriteError`, with the
observation code and the detail text (the unreadable event record, the
`LEAP SECONDS` time system, or the field that would read back changed) copied
with `sidereon_rinex_obs_write_result_get_code` and `_get_detail`.
`SidereonAntexError` names every `AntexError` variant through
`SidereonAntexErrorKind`, with its section count behind `has_sections`; the
antenna id, record, field, value, frequency and reason are copied with
`sidereon_antex_result_error_text`. The RINEX clock and BLQ results are
described in their sections below. `_get_text` copies the text of a written
result and refuses a refused one the way the plain writer does; the message the
result owns is not overwritten by later calls.

`sidereon_rinex_repair_obs` keeps its repair handle when the repaired product
cannot be written: the actions and remaining lint stay readable,
`sidereon_rinex_repair_text` refuses with the writer's text, and
`sidereon_rinex_repair_text_result` returns the refusal as a
`SidereonRinexObsWriteResult`. `sidereon_rinex_repair_crinex_text` names why a
repair has no CRINEX output instead of reporting that none is available.

## SP3 merge agreement

`SidereonSp3EpochAgreement` and `SidereonSp3AgreementSummary` carry a present
flag beside every spread, and an absent spread is NaN, never 0. A zero spread
is a measured agreement of two or more sources. An epoch whose cells were all
single-source has no position spread, and a cell that carries a clock with no
orbit (an SP3 record whose coordinates are the missing-orbit sentinel) has no
position at all, so a merge whose accepted cells are all clock-only reports both
position fields absent while its clock fields can still be present.

## RINEX observation epochs and carrier phase

`SidereonRinexObsEpoch.has_epoch` is false for an event record whose epoch
fields are blank, which RINEX 2.11 and 3.05 allow for an event without a
significant epoch; its calendar fields are then 0 with a NaN second. Such an
event is written back with blank epoch fields.

`sidereon_rinex_obs_carrier_phase` reads each epoch under the header in effect
at it, so a phase shift or GLONASS channel an event declares applies to the
epochs after the event. Every row is copied whatever the header says of its
`SYS / PHASE SHIFT` correction. `phase_shift_status` is
`SIDEREON_RINEX_CORRECTION_STATUS_AVAILABLE` with the correction in
`phase_shift_cycles`, `_UNKNOWN` where the only covering record names just the
constellation, or `_AMBIGUOUS` where records in one header block give the
signal different corrections; the cycles are NaN for the last two.
`phase_shift_conflict_count` counts an ambiguous row's corrections, and
`sidereon_rinex_obs_carrier_phase_conflicts` copies them in record order as
`SidereonRinexPhaseShiftCorrection` values, with `has_cycles` false for a blank
correction.

`SidereonArcEpochV2` adds an optional exact gap epoch without changing the
layout or behavior of `SidereonArcEpoch`. Use the `_v2` cycle-slip and smoothing
routes when exact epoch differences matter; set `has_gap_epoch` and pass a live
`SidereonExactEpoch` handle, or leave the flag false to use the legacy floating
gap coordinate. The V2 calls borrow those handles only for the call.

Bias parser failures preserve their engine variant and payload in
`sidereon_last_bias_error` and `sidereon_last_bias_error_text`. Read both on the
same thread as the failed parse; another ordinary bias operation clears the
thread-local failure, while reading either accessor does not.

`sidereon_bias_sinex_to_text` and `sidereon_code_dcb_to_text` write UTF-8 text
through the variable-length buffer contract. Their `_to_bytes` counterparts
preserve source bytes exactly, including invalid UTF-8; the text routes refuse
such a source with `SIDEREON_BIAS_ERROR_KIND_INVALID_UTF8_LINE` and its line
number. Other exact-representation refusals preserve the core `BiasError` kind,
numeric payload, scale and text through the same thread-local accessors. The
four routes leave the old reader and status ABI unchanged.

## GNSS calendar fields

`sidereon_gnss_seconds_of_week_from_calendar` refuses fields that name no
calendar date and time (a month outside 1..=12, a day outside the month, an
hour outside 0..=23, a minute outside 0..=59, a second outside 0..=60) with
`SIDEREON_STATUS_INVALID_ARGUMENT`, leaving NaN in `*out_sow_s`.
`sidereon_gnss_week_from_calendar` reports such a date absent, as it does a
date before the week epoch or a scale without GNSS weeks.

## RINEX clock products

A `SidereonRinexClock` keeps the text it reads as its authority: every header
line with its exact label and payload, and every body line in order, including
blank lines, `AR`, `AS`, `CR`, `DR` and `MS` records, continuation lines, and
after `sidereon_rinex_clock_parse_lossy` the lines that do not read as a record.
`sidereon_rinex_clock_to_text` restates an unedited product byte for byte, line
terminators included. `sidereon_rinex_clock_parse` fails on the first line that
does not read; `sidereon_rinex_clock_parse_result` returns that failure typed.

`sidereon_rinex_clock_info` reports the version, column layout, satellite
system, time system (`GPS`, `GLO`, `GAL`, `QZS`, `BDS`, `IRN`, `UTC`, `TAI`),
how it was established (declared, defaulted to the 3.00 default, unrecognized,
conflicting, or built), the time scale when it resolves to one, and the counts
of every view. `GLO` is read in UTC in every version; `IRN` has no core time
scale, so its records keep their civil epochs and have no instant, and
`has_time_scale` is false. `sidereon_rinex_clock_time_system_label` copies the
label of an unrecognized or conflicting `TIME SYSTEM ID`.

The views are:

- `sidereon_rinex_clock_header_records`: an owned snapshot of every header line,
  read with `sidereon_clock_header_records_get` (line number, label column, how
  the fields were read and the typed field's numbers), `_text` (the line, label
  or payload) and `_field_text` (the typed field's text parts, in the order
  `SidereonClockHeaderFieldKind` lists for each kind).
- `sidereon_rinex_clock_records`: an owned snapshot of every data record in file
  order, including duplicate records for one name and epoch. Each
  `SidereonClockRecord` carries its type, canonical satellite (for `AS`), civil
  epoch, instant, declared values (bias first, up to six), values present beyond
  the declared count with their positions, source line and span, and how its
  lines were read. `sidereon_clock_records_name` copies its name.
- `sidereon_rinex_clock_series` and `_series_for`: the per-satellite samples of
  the `AS` records whose epoch resolves to an instant. `SidereonClockPoint`
  carries the epoch, the bias and every declared value after it (bias sigma,
  rate, rate sigma, acceleration, acceleration sigma), with unused entries NaN.
- `sidereon_rinex_clock_skipped_records`: the records outside the series.
- `sidereon_rinex_clock_diagnostics`: every line a lossy read kept without
  reading it, and header time-system errors, each with a typed
  `SidereonRinexClockError`; `sidereon_rinex_clock_diagnostic_text` copies its
  text parts.
- `sidereon_rinex_clock_notices`: non-fatal findings, such as a defaulted time
  system, a 3.04 file without `TIME SYSTEM ID`, nonconforming header records,
  and records carrying surplus values or read at the other layout's columns or
  as whitespace-separated values.
- `sidereon_rinex_clock_source_line`: one source line by line number, which
  holds a record's seconds field exactly as written.

`sidereon_rinex_clock_set_time_system`, `_set_record_values`, `_insert_record`,
`_remove_record`, `_remove_records` and `_set_records_values` edit a product in
place after checking the whole change: an edit the writer would refuse,
including one that would drop a record's surplus values, changes nothing. Each
returns its status and, when its `out_result` is not NULL, an owned
`SidereonRinexClockResult`; a removal's result carries the removed record.
`sidereon_rinex_clock_from_points` builds a product from per-satellite samples
in a stated time scale, every declared value kept.

`sidereon_rinex_clock_to_text_result` writes under a `SidereonClockWritePolicy`
(`sidereon_clock_write_policy_init` allows no departure). An epoch no
microsecond text states exactly is refused, or with
`nearest_microsecond_epochs` allowed written at the nearest microsecond and
reported as a `SidereonClockWriteDeparture` naming the record, its epoch and,
through `sidereon_rinex_clock_result_departure_text`, its name and the epoch
text written. Values are never approximated. A product built in GLONASS system
time is refused as `SIDEREON_RINEX_CLOCK_ERROR_KIND_UNSUPPORTED_TIME_SCALE`.

`sidereon_rinex_clock_bias_at_civil` interpolates at a civil epoch in the
product's own time scale, so a UTC product answers a `23:59:60` query on a
leap-second day and interpolates across it by elapsed time;
`sidereon_rinex_clock_bias_at_epoch` takes a scale-tagged instant and
`sidereon_rinex_clock_bias_at_gps_seconds` GPS seconds. An unavailable bias is
reported with `*out_available` false and NaN. `sidereon_civil_to_clock_epoch`
converts civil fields in a time scale to the instant a record at that epoch
holds. The civil routes, `sidereon_civil_to_gps_seconds` included, read the
second as the shortest decimal of the double given, every digit kept, so
`59.9999996` names that epoch rather than rounding into the next minute.

## ANTEX products

A `SidereonAntex` retains every record ANTEX 1.4 defines and keeps absent
records absent. `sidereon_antex_header` reports `ANTEX VERSION / SYST`,
`PCV TYPE / REFANT` (so relative values can be told apart from absolute ones;
`sidereon_antex_header_text` copies the reference antenna), the number of header
comments and whether `END OF HEADER` is present. `sidereon_antex_outer_comment`
copies the comments between and after the blocks with the number of blocks
before each. `sidereon_antex_block` returns every antenna block in file order,
and `sidereon_antex_antenna_at` and `sidereon_antex_satellite_antenna` the block
valid at an epoch. `sidereon_antex_skipped_records` counts the inconsistent
records a forgiving read passed over.

`sidereon_antenna_info` reports a block's kind, `DAZI` and
`ZEN1 / ZEN2 / DZEN` (each behind a present flag), whether it carries
`# OF FREQUENCIES` and `SINEX CODE`, its validity bounds and the counts of its
method records, comments and frequency sections. `SidereonAntexDateTime` holds
a validity bound exactly: the fraction of the second is
`fraction_digits / 10^fraction_scale`, every digit the `F13.7` field states.
Frequency sections are kept in file order, and a repeated label keeps every
section: `sidereon_antenna_pco` and `sidereon_antenna_pcv` refuse a label whose
sections differ as `SIDEREON_ANTEX_ERROR_KIND_AMBIGUOUS_FREQUENCY`.
`sidereon_antenna_frequency`, `_frequency_label` and `_frequency_pcv_samples`
read each section and its `START OF FREQ RMS` section.

Every ANTEX failure is typed: `sidereon_last_antex_error` and
`sidereon_last_antex_error_text` report the most recent one on the thread, and
`sidereon_antex_parse_result` and `sidereon_antex_encode_result` return it owned.

## Terrain

A DTED posting holding the null value (all bits set) is an unknown elevation.
`sidereon_dted_tile_get_elevation` refuses it, and
`sidereon_last_dted_tile_error` reports `SIDEREON_DTED_TILE_ERROR_KIND_NULL_POSTING`
with the posting; every `DtedTileError` variant is typed the same way. A terrain
lookup that weights a null posting no neighbouring tile answers is refused, and
so is a lookup served by a tile whose DSI states a horizontal datum other than
WGS84: `sidereon_last_terrain_lookup_error` reports the tile, the posting or the
datum, and each batch result carries the same `SidereonTerrainLookupError`.
`sidereon_dted_tile_horizontal_datum` reads a tile's datum. The terrain-store
converter refuses a non-WGS84 tile, and the store parser refuses a tile id
outside the coordinate domain or bounds that are not its cell's edges, each as
its own `SidereonTerrainStoreErrorKind`.

## BLQ ocean-loading blocks

`sidereon_blq_parse` reads every station block of a BLQ file into a
`SidereonBlqBlocks` list. Each block keeps its station, its coefficients in the
supported constituent order, and every comment and column-order header line in
input order with its placement (`sidereon_blq_blocks_comment`).
`sidereon_blq_blocks_new`, `_push` and `_push_comment` build a list.
`sidereon_blq_blocks_to_text_result` writes the whole list as one file, carrying
a column-order header across blocks as the parser does, and
`sidereon_blq_block_to_text_result` writes one block; a block the parser would
not read back unchanged is refused with its index and a
`SidereonBlqWriteErrorKind`. A parse refusal reports its line and a
`SidereonBlqParseErrorKind`, with the station, token or label it names copied
by `sidereon_blq_result_error_text`.

## Positioning and correction streams

`SidereonSppModelOptions` selects the receiver QZSS clock (`GPS` or `Separate`)
and troposphere model (`RTKLIB` or `SaastamoinenNiell`). Initialize it with
`sidereon_spp_model_options_init`; its fields are checked `uint32_t` tags, so an
unknown value is refused rather than interpreted as an enum. The default
troposphere model is `SaastamoinenNiell`. Surface weather of 0 hPa, 0 K and 0, which
the init functions write, is not stated weather: the solve takes the standard
atmosphere at the receiver's height. Other values apply as they are. The additive
`*_with_models` SPP, broadcast-SPP, and RINEX-SPP entry points,
`sidereon_solve_spp_v2_with_models_at_exact_epoch`,
`sidereon_solve_broadcast_with_models_at_exact_epoch`,
`sidereon_sbas_solve_broadcast_v2_with_models_at_exact_epoch`,
`sidereon_ssr_solve_broadcast_v2_with_models_at_exact_epoch`, and
`sidereon_solve_spp_batch_v2_serial` accept these choices. Static callers use
`SidereonStaticPositionOptionsV2` and
`sidereon_static_position_options_v2_init`. Input and options layouts without these
fields use the same defaults.

`sidereon_ppp_corrections_build_with_validity_and_tide_constants` selects strict
or permissive validity and either `Conventions` or `IersRoutine` station-tide
constants. It returns a typed `SidereonPppCorrectionsErrorKind` on refusal and
stores a before/after-coverage degradation reason on a successful handle;
`sidereon_ppp_corrections_degraded_reason` reads that reason. The original
builder keeps its existing default behavior.

An ionosphere-corrected SPP or static solve leaves out a satellite whose carrier
does not resolve (a GLONASS satellite with no channel, or a channel outside the
`-7..=6` FDMA allocation) and reports it as a rejected satellite with
`SIDEREON_SPP_REJECTION_REASON_IONOSPHERE_CARRIER_UNRESOLVED`; the rest of the
epoch is solved. The RINEX RTK arc builders form a satellite's measurement from
the first configured pair whose carriers resolve and report every measurement
no pair resolves through `sidereon_rtk_rinex_arc_unresolved_carriers` and
`sidereon_rtk_rinex_dual_frequency_arc_unresolved_carriers`, naming the
receiver, epoch, satellite and observable.

The legacy ephemeris-source result structs retain their boolean `degraded`
fields. Immediately after a broadcast, precise, SP3, SBAS, or SSR source-state
or transmit-clock query, call `sidereon_last_degrade_reason` on the same
operating-system thread to read its typed `None`, `BeforeCoverage`, or
`AfterCoverage` reason without changing those existing struct layouts. After
validating output pointers, each listed query clears the record before source
lookup, including empty results and errors, and writes its typed result before
returning; another listed query replaces it.

`sidereon_sgp4_last_error_info` returns the typed SGP4 failure category and its
engine error code or resonance-step budget when applicable. The budget refusal
therefore remains available as an integer payload as well as in the thread-local
message.

`sidereon_rtcm_message_encode` and `sidereon_rtcm_message_to_frame` refuse a
message whose satellite or signal lists the masks or satellite fields cannot
state, instead of writing another satellite. `sidereon_satellite_id_to_sbas_prn`
converts only the SBAS slots `S20`..`S58`, and
`sidereon_sbas_store_unassigned_mask_corrections` counts, per mask number, the
corrections a GEO addressed to mask bits that name no satellite.

## Outputs of a refused call

A call that is refused writes every output it was given: a handle is NULL, a
number zero, a flag false and an enumeration its first value, or the value the
function's comment names. A status inside an output never says success: the rows
of the batch calls hold an error status, and a solve, test or lookup status holds
a value for a result that is not there. An error kind may say `NONE`; it
describes engine errors only. This holds for a null input and also
when another output pointer is NULL. An output array is written over the elements
the call would have filled. Check the status first: a zero from a refused call is
not a result.

These outputs are left as they are:

- a buffer with a separate length and a count of written elements, where the
  count is zero,
- the arrays of `sidereon_inertial_simulate_increments` and
  `sidereon_inertial_simulate_trajectory`,
- state that a call updates in place, such as that of
  `sidereon_ppp_filter_update`.

Do not let an output overlap an input or another output unless the function's
comment allows it. The outputs of such a call are unspecified when it is refused.

## Generic engine error ABI

The generic engine error ABI provides versioned, structured core diagnostic reporting across public operations without discarding engine error variants or payload fields.

### Error inspection and reset

- `sidereon_last_engine_error_info`:
  ```c
  SidereonStatus sidereon_last_engine_error_info(SidereonEngineErrorInfo *out);
  ```
  Copies the summary record for the most recent generic engine error on the current OS thread. `SidereonEngineErrorInfo` carries:
  - `family`: the `SidereonEngineErrorFamily` enum identifying the subsystem.
  - `payload_len`: length in bytes of the UTF-8 JSON payload, excluding any null terminator.
  When no engine error is retained on the thread, it returns `SIDEREON_STATUS_OK` with `family` set to `SIDEREON_ENGINE_ERROR_FAMILY_NONE` (0) and `payload_len` set to 0. Calling this function does not clear the retained record.

- `sidereon_last_engine_error_payload`:
  ```c
  SidereonStatus sidereon_last_engine_error_payload(
      uint8_t *out,
      size_t len,
      size_t *out_written,
      size_t *out_required
  );
  ```
  Copies the retained Schema 1 UTF-8 JSON payload using the standard two-pass caller-buffer convention. Calling with a NULL `out` pointer and `len` 0 writes 0 to `*out_written` and reports the required buffer size in `*out_required`. If `len` is smaller than the required payload length, the function returns `SIDEREON_STATUS_INVALID_ARGUMENT`, writes 0 to `*out_written`, reports the required length in `*out_required`, and rejects the call without copying partial data. Reading the payload or encountering a short buffer retains the payload for subsequent calls.

- `sidereon_clear_engine_error`:
  ```c
  void sidereon_clear_engine_error(void);
  ```
  Explicitly clears the generic engine error retained in thread-local storage on the calling thread. It resets only the generic engine error TLS slot; legacy diagnostic text (`sidereon_last_error_message`) and family-specific error slots remain unchanged.

### Error families and Schema 1 payload

`SidereonEngineErrorFamily` provides stable numeric discriminants across core subsystems: `NONE` (0), `RTK` (1), `STATIC_REFERENCE` (2), `TRLS` (3), `ILS` (4), `SPK` (5), `CDM` (6), `TDM` (7), `FUSION` (8), `FUSION_STATE_CODEC` (9), `ALLAN` (10), `POWER_LAW_NOISE` (11), `FRAME_CATALOG` (12), `SIDEREAL` (13), `ATMOSPHERE` (14), `SOURCE_LOCALIZATION` (15), `GEODETIC_TIME_SERIES` (16), `NORMALITY` (17), `TRACK` (18), `PRECISE_SAMPLES` (19), `PRECISE_INTERPOLANT` (20), `SPACE_WEATHER` (21), `ARAIM` (22), `REDUCED_ORBIT` (23), `REDUCED_ORBIT_SOURCE` (24), `PIECEWISE_ORBIT` (25), `ORBIT_FIT` (26), `ELEMENTS` (27), `EQUINOCTIAL` (28), `RTN_FRAME` (29), `ANOMALY` (30), `PROPAGATION` (31), `DECAY` (32), `DGNSS` (33), `SCENARIO` (34), `CATALOG` (35), `EXACT_CACHE` (36), `TCA` (37), `ALMANAC` (38), `OBSERVE` (39), `BODY_OBSERVATION` (40), `LOOK_ANGLE` (41), `PASS` (42), `EVENT_FINDER` (43), `FRAME_TRANSFORM` (44), `CONJUNCTION` (45), `FACADE` (46), `SPP` (47), `SPP_POLICY` (48), `SUN_MOON` (49), and `UNKNOWN` (999).

The payload is formatted as a versioned UTF-8 JSON tree:
- `schema_version`: integer schema revision (`1`).
- `family`: string name of the family (`"spp"`, `"rtk"`, `"tdm"`, etc.).
- `operation`: string name of the producing C API function.
- `error`: structured error object containing:
  - `kind`: string name of the specific core error variant.
  - `fields`: object containing variant-specific typed fields.

Floating-point numbers in payload fields are represented losslessly as exact float objects:
```json
{
  "decimal": "123.456",
  "bits_hex": "405edd2f1a9fbe77"
}
```
This preserves IEEE-754 binary64 bit patterns, signed zeroes, subnormals, and non-finite values (infinity and NaN) without decimal conversion distortion or floating-point rounding.

### Lifecycle, thread isolation, and coexistence

- **Producing calls**: Every producing C API operation clears the generic engine error slot on entry before validating its arguments.
- **Readers and cleanup**: Query functions (`sidereon_last_engine_error_info`, `sidereon_last_engine_error_payload`), handle inspection methods, and `*_free` functions retain the error slot intact.
- **Thread isolation**: Each operating system thread maintains its own thread-local storage slot. Concurrent calls on separate threads do not interfere with or overwrite each other's error state.
- **Coexistence with legacy and family-specific ABIs**: Clearing the generic slot via `sidereon_clear_engine_error` does not clear legacy diagnostic text (`sidereon_last_error_message`). Existing family-specific error mechanisms (such as terrain error text, bias error records, SGP4 error info, and RTCM error records) remain active and are retained according to their own documented contracts. Legacy status codes and messages remain fully supported compatibility APIs.

### Row-owned batch SPP error ABI

Batch SPP operations provide handle-owned error inspection for individual batch epochs:

```c
SidereonStatus sidereon_spp_batch_error_info(
    const SidereonSppBatch *batch,
    size_t index,
    SidereonEngineErrorInfo *out_info
);

SidereonStatus sidereon_spp_batch_error_payload(
    const SidereonSppBatch *batch,
    size_t index,
    uint8_t *out,
    size_t len,
    size_t *out_written,
    size_t *out_required
);
```

- **Successful epochs**: When epoch `index` solved successfully, `sidereon_spp_batch_error_info` writes `family = SIDEREON_ENGINE_ERROR_FAMILY_NONE` and `payload_len = 0`, and `sidereon_spp_batch_error_payload` sets `*out_written = 0` and `*out_required = 0`.
- **Failed epochs**: When epoch `index` failed, `out_info` reports the row's error family and payload size, and `sidereon_spp_batch_error_payload` copies the row's Schema 1 JSON payload under the standard two-pass caller-buffer protocol.
- **Ownership and lifecycle**: The row error detail belongs to the `SidereonSppBatch` handle itself. It is stored per row independently of global thread-local storage and is not overwritten by subsequent operations executed on the thread.
- **Solution extraction**: When extracting an epoch solution with `sidereon_spp_batch_solution(batch, index, &sol)`, a failed epoch returns `SIDEREON_STATUS_SOLVE`, retains generic thread-local storage, updates legacy diagnostic text (`sidereon_last_error_message`) with the row cause, and leaves the batch's row-owned error detail intact.
- **Buffer lifetime**: Bytes copied into caller-allocated buffers survive subsequent destruction of the batch via `sidereon_spp_batch_free`.
- **Compatibility**: Legacy batch error inspection (`sidereon_spp_batch_error`) and status returns continue to function as compatibility APIs.

`sidereon_locate_source_batch` keeps the errors of its rows too: `sidereon_source_batch_solution` returns the status of the single call for an event that was not solved and records its message and engine error, both with `sidereon_locate_source_batch` as the name of the function, which `sidereon_last_error_message` and `sidereon_last_engine_error_payload` read.

RINEX-SPP per-epoch results expose the same row-owned family and Schema 1 JSON
contract through `sidereon_rinex_spp_solution_error_info` and
`sidereon_rinex_spp_solution_error_payload`. Successful rows report family
`SIDEREON_ENGINE_ERROR_FAMILY_NONE` and zero payload length. Failed rows retain
their `SolvePolicyError` family and structured cause in the solutions handle;
the existing `sidereon_rinex_spp_solution_error` diagnostic string remains
available for compatibility.

## IONEX vertical-TEC products

`sidereon_ionex_parse` reads an IONEX 1 product from a byte buffer and yields an
owned `SidereonIonex` handle released with `sidereon_ionex_free`.
`sidereon_ionex_parse_with_warnings` yields the same product plus an owned
`SidereonIonexWarningList` released with `sidereon_ionex_warning_list_free`; a
refused parse transfers no owned handle and leaves every output pointer it can
write NULL. Both outputs are cleared before either is validated, so passing
NULL for one of them still leaves the other NULL rather than whatever it held.
The two output slots must be disjoint from each other and from the bytes at
`data`. Internal reader temporaries are a separate matter: the parser allocates
while it reads and releases before it returns.
The warning list reports its length through
`sidereon_ionex_warning_list_count`, the typed numeric payload of one finding
through `sidereon_ionex_warning_get_info`, and two strings through
`sidereon_ionex_warning_get_label` and `sidereon_ionex_warning_get_message`,
both on the shared caller-buffer convention. An index past the end returns
`SIDEREON_STATUS_INVALID_ARGUMENT` rather than reading anything. The label is
the record label or the map kind the finding concerns, and is empty for a
finding this binding does not name; the message is always the engine's own
text, so a finding added to the engine later still reads. `SidereonIonexWarningInfo`
carries the line, map number, exponent and the line that set it, the declared
map count with the TEC and total map counts, the declared interval with the
spacing actually found, the node latitude and longitude, and the declared and
actual epochs behind a `has_epochs` flag. Both epochs are whole seconds:
`declared_epoch_j2000_whole_s` and `maps_epoch_j2000_whole_s` hold them exactly
as `int64_t`, and `declared_epoch_j2000_s` and `maps_epoch_j2000_s` are those
integers converted to a double once, which is exact up to 2^53 seconds in
magnitude. An epoch in a form other than the reader's own leaves `has_epochs`
false rather than writing a NaN or a rounded neighbour.

`sidereon_ionex_to_ionex_text` serializes a product back to IONEX 1 text on the
same caller-buffer convention. It is fallible: a value no exponent writes
exactly in `I5`, an axis or header field its IONEX field cannot hold, a map
epoch whose civil year the `I6` epoch field cannot hold, and a
`MAPPING FUNCTION` code that does not read back as itself are each refused with
a status and a thread-local message. The `MAPPING FUNCTION` field holds a code
of at most four characters without blanks, so the refused codes are a blank
code, a code containing a blank, a custom code longer than four characters, and
a custom code spelling one the spec names, such as `COSZ` set through
`SIDEREON_IONEX_MAPPING_FUNCTION_KIND_OTHER`, which would read back as the
standard `COSZ` rather than as the custom code. A refusal reports a required
length of zero and writes nothing, so an empty result never reads as a
successful empty file.

`sidereon_ionex_skipped_records` reports how many records a forgiving read
passed over: an `AUX DATA` block counts as one, as do each unrecognized header
record and each summary record that could not be read. A product built from
samples reports zero.

`sidereon_ionex_get_header` clones a product's header into an owned
`SidereonIonexHeader`, and `sidereon_ionex_header_new` and
`sidereon_ionex_header_clone` build one directly; all three are released with
`sidereon_ionex_header_free`. The handle is the only header authority: the
product keeps its own copy, and editing a handle never reaches back into a
product built from it. Typed getters and setters cover the format version, the
satellite system, program, agency and date strings, the interval, the elevation
cutoff, the observables description, the station, satellite and map counts, the
`MAPPING FUNCTION` declaration, and the description and comment lists. An
optional count is read as a value and a separate presence flag, so a file that
omits the record reads as absent rather than as zero. Every string route copies
the exact UTF-8 bytes the product carries, with no terminator added and no
trimming, on the shared caller-buffer convention.
`sidereon_ionex_header_get_mapping_declaration` reports whether the product
declares a mapping function and which code it names, and
`sidereon_ionex_header_get_mapping_function_code` copies the code's text
verbatim, including a code the spec does not name; a product with no record
reports a required length of zero.

Every exported IONEX and TEC-grid entry point states its own pointer
preconditions in the generated header: which arguments may be NULL and when,
what a length counts, whether an output buffer may overlap the handle it reads,
which call transfers ownership and which `_free` releases it, and that text is
copied with no NUL terminator appended. A NULL where the contract does not
allow one is refused with `SIDEREON_STATUS_NULL_POINTER` rather than
dereferenced; the `_free` calls return nothing and accept NULL as a no-op. No
route validates a non-null pointer, so a pointer that is not live and aligned
for the whole call is undefined behavior. Where a call has more than one
writable output -- a value and its presence flag, a count pair, an evaluation
and its error detail, a grid and its error, the four standalone-grid
dimensions -- every non-null output is cleared before any output is validated,
so a NULL in one position never leaves another output holding what the caller
left in it.

`sidereon_ionex_header_new` declares no mapping function: every record sits at
the value the spec gives for an unstated one and the handle carries no
`MAPPING FUNCTION` record. The same header is used wherever a builder takes a
`SidereonIonexHeader *` and the caller passes NULL, including
`sidereon_ionex_from_tec_samples`, `sidereon_ionex_from_tec_samples_with_header`
and the `header` field of `SidereonTecGridSamples`. A product on an undeclared
header reports `has_assumed_mapping` true with kind
`SIDEREON_IONEX_ASSUMED_MAPPING_KIND_ABSENT` on a successful slant row under the
default `SIDEREON_IONEX_MAPPING_POLICY_SINGLE_LAYER`, is refused under
`SIDEREON_IONEX_MAPPING_POLICY_DECLARED`, and writes back no `MAPPING FUNCTION`
record. Call `sidereon_ionex_header_set_mapping_function` with
`SIDEREON_IONEX_MAPPING_FUNCTION_KIND_COS_Z` to declare the factor the engine
applies; a declared `COSZ` reports no assumed mapping, satisfies the `Declared`
policy, and writes back a `MAPPING FUNCTION COSZ` record.

`sidereon_ionex_slant_delay` evaluates one slant ionospheric group delay in
positive meters under the engine default policy, which refuses a query outside
the product's coverage, one whose interpolation weights a node the product
gives as non-available, and a product whose height maps do not give every node
one height. It sets `*out_delay_m` to 0.0 before reading any other argument
and leaves 0.0 there on every refusal, so the status is the only thing that
separates a refusal from a zero-TEC product; the typed routes below return a
NaN delay on a refusal instead. `sidereon_ionex_slant_delay_with_policy` takes an explicit
`SidereonIonexSlantPolicy` and reports a `SidereonIonexSlantDelayEvaluation`,
and `sidereon_ionex_slant_delay_with_coverage_policy` is the same call with
only the coverage field chosen. Both take an optional
`SidereonIonexSlantError` output that may be NULL; when it is not, a refusal
fills it with the typed detail and the evaluation keeps a NaN delay whose
status is not valid, so a refused result cannot be read as a nominal zero. The
text of an `Other` mapping code named by a scalar refusal stays on the product:
read it with `sidereon_ionex_header_get_mapping_function_code` while the handle
lives. Neither the scalar evaluation nor its typed error owns any text of its
own; the engine's message for a scalar refusal is the thread-local one, which
the next failing call in this thread overwrites. A caller who wants an owned
complete result for a single query passes a one-row request array to
`sidereon_ionex_slant_delay_results` and reads row 0: that list owns both the
message and the mapping code.

The evaluation status reports its three conditions independently rather than
collapsing them into one enum. `has_held` with `coverage_error` names the
coverage miss an explicit hold policy held the value through; `has_degraded`
with `gap` names the map, the cell and the four indexed corners a renormalizing
policy interpolated around, with the wrapped column carried in
`lon_index_next`; and `has_assumed_mapping` with `assumed_mapping` names what a
product declares where the single-layer factor mapped a product declaring
anything but `COSZ`. `is_valid` is true when the value was neither held nor
degraded; an assumed mapping does not make it false, because most published
global products declare something other than `COSZ`.

`sidereon_ionex_slant_delays` evaluates a request array into a caller-allocated
array of doubles under the default policy. It allocates nothing, and the first
row the engine refuses fails the whole call and leaves every output element
zero. The output array is validated and zeroed before any other argument is
read, so whenever `out_delays_m` and `count` describe storage the call can
write, that storage holds `count` zeroes on a null product and on a null
request array with a nonzero count too. The output pointer itself is outside
that promise: a NULL one with a nonzero count is `SIDEREON_STATUS_NULL_POINTER`
and a count no slice can span is `SIDEREON_STATUS_INVALID_ARGUMENT`, and
neither writes anything, because neither names storage to initialize. `sidereon_ionex_slant_delay_results` is the loud form: it takes an
explicit policy and yields an owned `SidereonIonexSlantResultList` released with
`sidereon_ionex_slant_result_list_free`. Every input row appears in the list in
its input order, whether the engine gave it a value or refused it, including a
row whose receiver geometry or carrier frequency the engine rejects. The call
itself fails only on a malformed argument: a null product, a null request array
with a nonzero count, an unrecognized policy tag, or a null output pointer, and
no list is transferred then. `sidereon_ionex_slant_result_list_count` reports
the row count, `sidereon_ionex_slant_result_get_row` copies one row, and
`sidereon_ionex_slant_result_get_message` and
`sidereon_ionex_slant_result_get_mapping_code` copy the engine's own text and
the `MAPPING FUNCTION` code the row names. The list owns both strings, so a row
stays readable after the product and header handles it came from are freed and
after any number of later failing calls.

Two kinds of row name a code. A failed row whose refusal is
`SIDEREON_IONEX_SLANT_REFUSAL_KIND_MAPPING_FUNCTION` reports the code its
declaration carries. A successful row whose `assumed_mapping` is
`SIDEREON_IONEX_ASSUMED_MAPPING_KIND_OTHER` reports the custom code the product
declared while the single-layer factor was applied: that kind names the case
without carrying its text, which the engine keeps only on the header, so the
list's copy is the only one that outlives the product. Any other row reports a
required length of zero, and a successful row reports zero for the message
either way, because a mapping code is mapping context rather than a failure.

A zero required length is therefore not by itself an absent declaration; the
row's typed fields keep the cases apart. A failed row separates them with
`mapping_declaration`, where `Declared` with `has_mapping_function` names a code
and `Absent` names no record. A successful row separates them with
`assumed_mapping`, where `Other` names a custom code, `Absent` names no record,
and `NoMapping` or `QFactor` name a standard code the accessor does not repeat.

A blank custom code is not excluded. `sidereon_ionex_header_set_mapping_function`
accepts `SIDEREON_IONEX_MAPPING_FUNCTION_KIND_OTHER` with a zero-length code, a
product built from that header keeps it, and a single-layer evaluation reports
it, so a successful row can report `Other` with a required length of zero
exactly as an `Absent` row does. Only serialization refuses a blank code, as it
refuses every code that does not read back as itself; that refusal belongs to
`sidereon_ionex_to_ionex_text` and does not reach construction or evaluation. Read `assumed_mapping`, not the length, to tell an
empty custom code from no declaration at all.

A row's `is_ok` selects which payload carries meaning. A successful row reads
`evaluation`; a failed row reads `status` and `error`, whose `kind` separates a
rejected input, a coverage miss, a weighted node without a value, and a product
that gives no slant delay under the requested policy, with a further value for
a failure this binding does not name. A coverage failure carries the same
coverage kind the status uses; a node failure carries the indexed corner masks;
and a slant refusal carries the height map number with the latitude and
longitude indices of the node, or the mapping declaration and the declared
code's kind.

The sample intermediate representation moves a whole grid across the boundary
without text. `SidereonTecGridSamples` takes caller-owned buffers in
`[map][latitude][longitude]` order with longitude varying fastest, and
`sidereon_ionex_from_tec_grid_samples` builds a product from it;
`sidereon_ionex_from_tec_samples` and
`sidereon_ionex_from_tec_samples_with_header` build one from a flat stream of
`SidereonTecSample` nodes. In both directions the presence flag is the
authority and the numeric slot follows it. On input a false flag marks a node
without a value and the matching number is ignored, so a caller need not write
NaN there; a present value must be finite, and an explicit zero is a value. On
output a node without a value writes NaN with its flag false.

An IONEX map epoch is a whole second, and the engine reads every epoch as
exactly one second or refuses it; nothing is rounded. A sample epoch arrives
either as a double of seconds since J2000 or as an `int64_t` of whole seconds:
`SidereonTecGridSamples` reads `map_epochs_j2000_whole_s` when it is non-NULL
and `map_epochs_j2000_s` otherwise, and a `SidereonTecSample` reads
`epoch_j2000_whole_s` when `has_epoch_j2000_whole_s` is true and
`epoch_j2000_s` otherwise. A double must hold a whole second exactly. One that
holds a fraction of a second, is not finite, or lies outside the `int64_t`
range names no map epoch and is refused as
`SIDEREON_TEC_SAMPLES_ERROR_KIND_EPOCH_NOT_REPRESENTABLE`, naming the input and
its index; the binding converts no double by rounding. A double states every
whole second only up to 2^53 seconds in magnitude, so a caller with an epoch
past that uses the integer form, which states every second. Zero-filled structs
select the double form, so existing callers keep working.

The builders return `SIDEREON_STATUS_INVALID_ARGUMENT` on a refusal of the
samples, with text naming the input and index in the thread-local message.
`sidereon_ionex_from_tec_grid_samples_result` and
`sidereon_ionex_from_tec_samples_result` take the same inputs and return the
refusal typed: they return `SIDEREON_STATUS_OK` whenever the call itself was
well formed, transfer the product only when one was built, and always transfer
an owned `SidereonTecSamplesResult`, released with
`sidereon_tec_samples_result_free`. `sidereon_tec_samples_result_get_outcome`
copies a `SidereonTecSamplesOutcome` whose `SidereonTecSamplesError` names every
engine `TecSamplesError` kind, with the short axis's node count or the refused
axis value where the kind carries one, and for the binding's own checks the
input (`SIDEREON_TEC_SAMPLES_INPUT_*`) and index a refusal names: a map epoch
or sample epoch that is not a whole second, a present value that is not finite,
or a value count that disagrees with the axes, with both counts.
`sidereon_tec_samples_result_get_message` copies the owned text. A structural
failure -- a NULL output, a NULL buffer with a nonzero count, a count no slice
can span, an unknown time scale tag -- leaves both outputs NULL, returns a
status that is not OK and allocates nothing.

NULL means a different thing in each of `SidereonTecGridSamples`' three groups
of pointer fields. The mandatory value buffers -- `map_epochs_j2000_s`,
`lat_nodes_deg`, `lon_nodes_deg` and `tec_maps_tecu` -- are read over the count
beside each and may be NULL only when that count is 0; since
`tec_map_value_count` must equal the product of the three node counts, a NULL
`tec_maps_tecu` means a grid with no cells at all. The presence buffers --
`tec_maps_present`, `rms_maps_present` and `height_maps_present` -- are
optional at every count: a NULL one reads all of that map's values as
present. The RMS and height stacks are gated by `has_rms_maps` and
`has_height_maps`; when a flag is false its buffers and its value count are not
read at all and may hold anything. `has_rms_maps`
and `has_height_maps` distinguish a product that carries no optional map from
one that carries a map whose every node is missing, which is not the same
thing. An absent map reports its flag false and a required length of zero; a
present map whose every node is missing reports its flag true, the full
flattened length, every presence flag false and every value NaN. That
distinction is asserted separately for each optional map, so a regression in one
does not hide behind the other. The authority for either map stays in the
engine; this binding reports what the engine holds and does not duplicate it.

Neither sample axis is required to run in a particular direction. A latitude
axis may run north to south or south to north and a longitude axis either way,
as long as `dlat_deg` and `dlon_deg` carry the sign that takes the first node of
their axis to the last; the engine refuses a step whose sign contradicts its
bounds. `sidereon_ionex_lat_nodes_deg` and `sidereon_ionex_lon_nodes_deg` copy
a product's axes in the product's own order. The standalone `SidereonTecGrid` is
a separate type with its own rule: its three axes must be strictly increasing.

`sidereon_ionex_tec_grid_samples_info` reports the axis lengths, the
signed steps, the shell geometry, the exponent and the flat value counts that
size every extraction buffer, and the extraction routes are
`sidereon_ionex_tec_grid_samples_epochs_j2000_s`,
`..._tec_maps_tecu`, `..._tec_presence`, `..._rms_maps_tecu`,
`..._rms_presence`, `..._height_maps_km`, `..._height_presence` and
`sidereon_ionex_tec_samples`. An absent optional map reports a required length
of zero rather than a buffer of zeros. Vertical TEC and RMS are TECU, height
offsets are kilometers above `HGT1`, angles are degrees, and a node epoch is
seconds since J2000 in the time scale the sample names. Every epoch output comes
from the engine's exact whole-second axis: `sidereon_ionex_map_epochs_j2000_s`
copies it as `int64_t`, exact at every magnitude;
`sidereon_ionex_tec_grid_samples_epochs_j2000_s` copies the same seconds each
converted to a double once; and each `SidereonTecSample` carries both, with
`has_epoch_j2000_whole_s` true, so the samples read back through the builders
as the epochs they came from.

The standalone regular TEC grid is a separate source with its own handle.
`sidereon_tec_grid_new` takes three strictly increasing axes and a flat value
buffer in epoch-latitude-longitude order with longitude varying fastest, plus
an optional presence buffer that may be NULL to mean every value is present. It
yields an owned `SidereonTecGrid` released with `sidereon_tec_grid_free`, and
an optional `SidereonTecGridError` output that may be NULL. The axis lengths
are reconciled before any buffer is read, so a count that overflows or
disagrees with the value count is refused without a slice ever being formed
over it, and no handle is transferred on any failure. Epoch coordinates are
`f64` Unix nanoseconds; because the axis is `f64`, adjacent nanoseconds are not
distinguishable at large magnitudes, and a query takes an exact `int64_t` that
the engine converts to that axis. Latitude and longitude are degrees on the
axes and TEC values are TECU. `sidereon_tec_grid_dimensions` reports the three
axis lengths and the flat value count, and
`sidereon_tec_grid_epochs_ns`, `sidereon_tec_grid_latitudes_deg`,
`sidereon_tec_grid_longitudes_deg`, `sidereon_tec_grid_values_tecu` and
`sidereon_tec_grid_value_presence` copy the stored axes and values out on the
shared caller-buffer convention. These copy from the engine's own immutable
getters and duplicate no state.

`sidereon_tec_grid_vtec_at_pierce_point` takes the pierce-point latitude and
longitude in degrees, the unit of the grid's own axes, and hands them to the
engine unchanged in the order the engine takes them, so a query on a node is
evaluated at that node exactly rather than a unit round trip away from it. It
reports the non-available nodes in both directions: the ones a renormalizing
policy interpolated around, and the ones a strict refusal names, so a strict
refusal no longer loses its indexed corners. A refusal leaves a NaN value and,
when the error output is not NULL, a typed detail naming the axis a query left
with the effective coordinate it left it at, the supplied and required value
counts of a count mismatch, or the indexed corner masks of a node failure.

The engine clamps the latitude to
`[-87.5, 87.5]` degrees, the band an IONEX grid covers, and evaluates at that
effective coordinate. The clamp applies on both pierce-point routes, the
convenience one and the complete typed one, and neither reports it: on a grid
whose latitude axis is `[80.0, 89.0]`, a query at 89 degrees returns the value
at 87.5 degrees with `SIDEREON_STATUS_OK`, `is_ok` true and no held,
degraded or gap marker, because nothing was interpolated around and no node was
missing. The longitude and the epoch are not clamped. Where the clamped
latitude still falls outside a narrower axis, the failure is an ordinary
out-of-bounds one and `axis_value` is the effective coordinate, 87.5, not the
89 the caller supplied. A caller who needs the supplied latitude back
has to keep it; the binding does not carry it through.

The clamp is a pair of comparisons, so it decides the two non-finite latitudes
differently, and both routes behave alike. A latitude of `+INFINITY` is above
the upper bound and evaluates at 87.5; `-INFINITY` is below the lower bound
and evaluates at -87.5. Either is then an ordinary success or an ordinary
out-of-bounds failure depending on the axis, and `axis_value` names the bound,
never an infinity. `NAN` compares false against both bounds, so no clamp
applies and the engine's shared validation refuses the query as an
`InvalidField` with field `latitude` and reason `not finite` -- which
`sidereon_tec_grid_vtec_at_pierce_point_result` hands back as owned text and
the convenience route leaves only in the thread-local message. The binding adds
no finite-angle check of its own in front of either case: the accepted inputs
are the engine's.

`sidereon_tec_grid_new` and `sidereon_tec_grid_vtec_at_pierce_point` are the
convenience routes. `SidereonTecGridError` is fixed width, so the two parts of
a failure that are text live in the thread-local message, which the next
failing call in this thread overwrites: the whole message, and the field label
and reason of an `InvalidField`, which that record names by kind alone.

`sidereon_tec_grid_new_result` and
`sidereon_tec_grid_vtec_at_pierce_point_result` are the complete typed routes.
They take the same inputs, keep the same angular contract, and return
`SIDEREON_STATUS_OK` whenever the call itself was well formed, handing back an
owned `SidereonTecGridResult` released with `sidereon_tec_grid_result_free`.
`sidereon_tec_grid_result_get_outcome` copies the fixed-width
`SidereonTecGridOutcome`: `is_ok`, the status the failure maps to, the vertical
TEC when there is one, the indexed corners a renormalized value was
interpolated around, and the same typed `SidereonTecGridError`.
`sidereon_tec_grid_result_get_message`, `sidereon_tec_grid_result_get_field`
and `sidereon_tec_grid_result_get_reason` copy the engine's whole text and the
exact `InvalidField` label and reason on the shared caller-buffer convention.
The result owns all three, so every detail still reads after the grid is freed
and after any number of later failing calls. A failure the engine adds after
this binding was written keeps its own text the same way, rather than being
reduced to a transient message and a broad kind.

A construction or query failure travels inside the result: the outer status is
`SIDEREON_STATUS_OK`, `*out_grid` stays NULL, and the result reports `is_ok`
false, which is how `sidereon_ionex_slant_delay_results` already carries a
refused row. A structural failure of the call itself - a null out-parameter, a
null buffer with a nonzero count, a count no slice can span, or a policy tag
this binding does not name - returns a status that is not OK, sets every
out-parameter to NULL, and allocates nothing, so no owned handle is left behind
a failing status. `sidereon_tec_grid_new_result` clears both of its outputs
before it validates either, so a null argument in either position still leaves
the other reading NULL rather than whatever the caller left in it. The grid and the result are independent allocations, each
with its own `_free`, and passing NULL to either is a no-op.

Both routes report the same typed kinds: the axes being too short, an axis that
does not increase, a dimension overflow, a value count mismatch carrying both
counts, an `InvalidField` naming an input the engine's shared validation
rejected, a node failure carrying the full indexed corner masks, a bound
failure carrying the axis and the coordinate it refused, and a kind for a
failure this binding does not yet name.
`SIDEREON_TEC_GRID_ERROR_KIND_VALUE_NOT_FINITE` is not one of the engine's: it
is this binding's own check on a value the caller marked present, made before
the grid is built, and `value_index` names the rejected entry. The engine never
saw that value, so the failure claims no engine field and no engine reason.

Policy fields are numeric tags validated by value; an unrecognized tag is
refused and no numeric tag is ever read as a Rust enum. The generated header
names every tag, so no call site has to spell a number. Coverage uses
`SIDEREON_IONEX_COVERAGE_POLICY_STRICT` and
`SIDEREON_IONEX_COVERAGE_POLICY_HOLD`; the missing-node field uses
`SIDEREON_IONEX_MISSING_NODE_POLICY_STRICT` and
`SIDEREON_IONEX_MISSING_NODE_POLICY_RENORMALIZE`, which
`sidereon_tec_grid_vtec_at_pierce_point` and its `_result` form take directly;
and the mapping field uses `SIDEREON_IONEX_MAPPING_POLICY_DECLARED` and
`SIDEREON_IONEX_MAPPING_POLICY_SINGLE_LAYER`, which is the default. Build a
policy with `sidereon_ionex_slant_policy_default`,
`sidereon_ionex_slant_policy_from_coverage` or
`sidereon_ionex_slant_policy_init`. The emission-epoch media batches take the
same policy for their IONEX correction: `SidereonEmissionMediaOptions` carries
`ionex_policy_enabled` and `ionex_policy`, and with the flag false, as
`sidereon_emission_media_options_init` and a zero-filled struct leave it, the
product is evaluated under the engine default policy.

The callback-driven ECEF entries the engine exposes as `tec_xyz` and
`iono_delay_xyz` are not bound here. They take a caller function that maps an
ECEF pierce point to longitude, latitude and altitude, and this binding has no
callback convention to hold one safely, so exposing them is separate ABI work
rather than an omission this surface closes over.

The layouts a foreign interface binds against:

```c
typedef struct {
    uint32_t coverage;      /* SIDEREON_IONEX_COVERAGE_POLICY_*     */
    uint32_t missing_nodes; /* SIDEREON_IONEX_MISSING_NODE_POLICY_* */
    uint32_t mapping;       /* SIDEREON_IONEX_MAPPING_POLICY_*      */
} SidereonIonexSlantPolicy;

typedef struct {
    bool has_missing;
    size_t map_number;      /* counts from 1 */
    size_t lat_index;
    size_t lon_index;
    size_t lon_index_next;  /* 0 on the cell that closes the circle */
    bool missing[4];
} SidereonIonexMissingNodes;

typedef struct {
    bool has_gap;
    SidereonIonexMissingNodes earlier;
    SidereonIonexMissingNodes later;
} SidereonIonexNodeGap;

typedef struct {
    bool is_valid;
    bool has_held;
    SidereonIonexCoverageErrorKind coverage_error;
    bool has_degraded;
    SidereonIonexNodeGap gap;
    bool has_assumed_mapping;
    SidereonIonexAssumedMappingKind assumed_mapping;
} SidereonIonexSlantDelayStatus;

typedef struct {
    double delay_m;         /* NaN on a refusal */
    SidereonIonexSlantDelayStatus status;
} SidereonIonexSlantDelayEvaluation;

typedef struct {
    SidereonIonexSlantErrorKind kind;
    SidereonIonexCoverageErrorKind coverage_error;
    bool has_gap;
    SidereonIonexNodeGap gap;
    SidereonIonexSlantRefusalKind refusal;
    size_t refusal_map_number;
    size_t refusal_lat_index;
    size_t refusal_lon_index;
    bool has_mapping_declaration;
    SidereonIonexMappingDeclarationKind mapping_declaration;
    bool has_mapping_function;
    SidereonIonexMappingFunctionKind mapping_function;
} SidereonIonexSlantError;

typedef struct {
    double lat_deg;
    double lon_deg;
    double azimuth_deg;
    double elevation_deg;
    int64_t epoch_j2000_s;
    double frequency_hz;
} SidereonIonexSlantRequest;

typedef struct {
    bool is_ok;
    SidereonStatus status;
    SidereonIonexSlantDelayEvaluation evaluation; /* when is_ok */
    SidereonIonexSlantError error;                /* when !is_ok */
} SidereonIonexSlantRowResult;

typedef struct {
    SidereonIonexWarningKind kind;
    size_t line;
    size_t map_number;
    size_t set_by_line;
    uint64_t declared_count;
    size_t tec_map_count;
    size_t all_map_count;
    uint32_t declared_interval_s;
    int64_t actual_spacing_s;
    int32_t exponent;
    double lat_deg;
    double lon_deg;
    bool has_epochs;
    double declared_epoch_j2000_s;       /* the whole second as a double */
    double maps_epoch_j2000_s;
    int64_t declared_epoch_j2000_whole_s; /* exact */
    int64_t maps_epoch_j2000_whole_s;
} SidereonIonexWarningInfo;

typedef struct {
    SidereonTecGridErrorKind kind;
    bool has_gap;
    SidereonIonexNodeGap gap;
    SidereonTecGridAxis axis;
    bool has_axis_value;
    double axis_value;
    size_t value_count;
    size_t expected_value_count;
    bool has_value_index;
    size_t value_index;
} SidereonTecGridError;

typedef struct {
    bool is_ok;
    SidereonStatus status;
    bool has_vtec;
    double vtec_tecu;              /* when has_vtec, else NaN */
    SidereonIonexNodeGap degraded; /* when a value was produced around a gap */
    SidereonTecGridError error;    /* when !is_ok */
} SidereonTecGridOutcome;

typedef struct {
    uint32_t time_scale;
    double epoch_j2000_s;          /* read when !has_epoch_j2000_whole_s */
    bool has_epoch_j2000_whole_s;
    int64_t epoch_j2000_whole_s;
    double lat_deg;
    double lon_deg;
    bool has_vtec_tecu;
    double vtec_tecu;
    bool has_rms_tecu;
    double rms_tecu;
    bool has_height_offset_km;
    double height_offset_km;
} SidereonTecSample;

typedef struct {
    uint32_t time_scale;
    const double *map_epochs_j2000_s;        /* read when the next is NULL */
    const int64_t *map_epochs_j2000_whole_s; /* NULL: read the doubles */
    size_t map_epoch_count;
    const double *lat_nodes_deg;
    size_t lat_node_count;
    const double *lon_nodes_deg;
    size_t lon_node_count;
    double dlat_deg;
    double dlon_deg;
    double shell_height_km;
    double base_radius_km;
    int32_t exponent;
    const double *tec_maps_tecu;
    const bool *tec_maps_present;   /* NULL means every value is present */
    size_t tec_map_value_count;
    bool has_rms_maps;
    const double *rms_maps_tecu;
    const bool *rms_maps_present;
    size_t rms_map_value_count;
    bool has_height_maps;
    const double *height_maps_km;
    const bool *height_maps_present;
    size_t height_map_value_count;
    const SidereonIonexHeader *header; /* NULL: unstated records, no MAPPING FUNCTION */
} SidereonTecGridSamples;

typedef struct {
    size_t map_epoch_count;
    size_t lat_node_count;
    size_t lon_node_count;
    double dlat_deg;
    double dlon_deg;
    double shell_height_km;
    double base_radius_km;
    int32_t exponent;
    bool has_rms_maps;
    size_t tec_map_value_count;
    size_t rms_map_value_count;
    bool has_height_maps;
    size_t height_map_value_count;
} SidereonTecGridSamplesInfo;

typedef struct {
    SidereonTecSamplesErrorKind kind;
    SidereonTecSamplesInput input; /* when has_index */
    bool has_index;
    size_t index;
    size_t node_count;             /* TooFewNodes */
    size_t value_count;            /* count mismatches the binding found */
    size_t expected_value_count;
    bool has_axis_value;
    double axis_value;             /* AxisOutOfRange */
} SidereonTecSamplesError;

typedef struct {
    bool is_ok;
    SidereonStatus status;
    SidereonTecSamplesError error; /* when !is_ok */
} SidereonTecSamplesOutcome;
```

## Precise-positioning velocity

## Total electron content

The precise-positioning TEC API exposes the core dual-frequency code and phase
geometry-free combinations, slant and vertical TEC conversion, phase-code arc
leveling, thin-shell mapping, ionospheric pierce points, and ordered multi-epoch
estimation. `SidereonTecLevelingResult` and `SidereonTecEstimate` are owned
handles with value-equality functions and matching `_free` functions. Variable
length identifiers and arrays use the binding's size-query contract and are not
truncated. Refusals retain a complete `SIDEREON_ENGINE_ERROR_FAMILY_TEC` JSON
detail record.

## Precise-positioning RAIM

The snapshot PPP integrity API exposes core RAIM configuration defaults, global
tests with and without geometry, per-satellite standardized residuals,
Brown snapshot-RAIM fault protection levels (which require positive redundancy), and the one-epoch solve/FDE drivers. Results and
identification records use owned handles with core-backed equality and matching
free functions. Satellite and ambiguity identifiers use lossless UTF-8 input
and size-query output contracts. RAIM, nested DOP, float-solve, and FDE
refusals retain their complete causes under
`SIDEREON_ENGINE_ERROR_FAMILY_PPP_RAIM`.

## Precise-positioning cycle-slip detection

The dual-frequency PPP cycle-slip API exposes the engine configuration,
Melbourne-Wubbena and geometry-free combinations, stateful update operations,
and ordered multi-epoch detection. `SidereonPppRunningMeanVariance` and
`SidereonPppSatelliteCycleSlipState` are mutable owned engine-state handles;
their accessors expose every stored field, and their equality and reset/update
operations delegate to the core. Detection results are owned handles with
lossless satellite identifiers, deterministic reason accessors, core-backed
equality, and matching free functions. Refusals retain nested configuration
causes under `SIDEREON_ENGINE_ERROR_FAMILY_PPP_CYCLE_SLIP`.

## Precise-positioning ambiguity preparation

The PPP preparation API exposes the core wide-lane/narrow-lane fixed-ambiguity
pipeline and float ambiguity-id cycle-slip tagging. Prepared epochs, ordered
maps, dropped-satellite lists, and split-arc metadata are retained in owned
handles with lossless identifier accessors, core-backed equality, overlap
guards, and matching free functions. Cycle-slip policy values are validated
before conversion. Wide-lane and ionosphere-free refusals retain every variant
field and nested cause under `SIDEREON_ENGINE_ERROR_FAMILY_PPP_PREP`.

## Kinematic precise point positioning

The kinematic PPP API exposes the core default configuration, validated motion
and process-noise models, and an owned mutable state carrying the full sorted
ambiguity map and covariance. Predict, correct, and ordered solve operations
delegate to the core EKF. Owned update summaries and epoch results expose state,
covariance, used satellites, SSR-bias exclusions, unplaced observations,
statuses, lossless identifiers, core-backed equality, and matching free
functions. Refusals retain complete variant fields and nested causes under
`SIDEREON_ENGINE_ERROR_FAMILY_PPP_KINEMATIC`.

The low-level precise-positioning range-rate model is available independently
of an SP3 handle. Initialize `SidereonPppVelocityConfig` with
`sidereon_ppp_velocity_config_init`, predict a row with
`sidereon_ppp_predict_range_rate_m_s`, or solve precomputed satellite states
with `sidereon_ppp_solve_velocity_least_squares`. Solutions retain the engine's
used/downweighted satellite lists and robust-solve metadata and are released
with `sidereon_ppp_velocity_solution_free`. PPP auto-initialization also accepts
the reference or canonical strategy through the additive `_with_strategy`
entry points.

The additive `SidereonPppFloatConfigV2` and `SidereonPppFixedConfigV2` inputs
carry residual-ionosphere estimation without changing the released config
layouts. `sidereon_solve_ppp_float_epoch` delegates a single epoch to the core
epoch solver. Low-level correction tables are built with
`sidereon_build_ppp_lookup` or `sidereon_build_ppp_lookup_with_validity`, then
read through the owned `SidereonPppCorrectionLookup` accessors and released
with `sidereon_ppp_correction_lookup_free`. Fixed solutions similarly expose
the complete ambiguity-search vectors and row-major matrices through an owned
`SidereonPppAmbiguitySearch` handle. Opaque PPP solutions and these new handles
have explicit core-backed equality functions; the documented plain-data PPP
structs compare field by field.

## Integrity

The direct post-solve integrity APIs are available without ephemeris handles or
solver coupling:

- Call `sidereon_raim` with satellite tokens, post-fit residuals, their
  variances, a `SidereonRaimWeightsMode`, false-alarm probability, and optional
  GNSS clock-system count. The default mode, `SIDEREON_RAIM_WEIGHTS_MODE_SOLUTION`,
  divides each residual by the standard deviation it was weighted by, as RTKLIB
  demo5 `valsol` does; `BY_SATELLITE` takes per-satellite inverse-variance
  weights instead, and `UNIT` uses sigma = 1 m, which on metre-scale residuals
  makes `fault_detected` saturate near 100%. The output is `SidereonRaimResult`
  with `fault_detected`, `test_statistic`, `threshold`, `worst_sat`, `dof`,
  `reduced_chi_square`, `rms_m`, and the weighted residual count. Use
  `sidereon_raim_normalized_residuals` to copy the per-satellite weighted
  residual rows with the standard `(NULL, 0)` size query contract.
  `sidereon_raim_for_solution` reads the residuals, variances and clock count
  from an SPP solution. Under `BY_SATELLITE` the weights are inverse variances:

  ```c
  SidereonFdeRaimWeight weights[6];
  for (size_t i = 0; i < 6; i++) {
      double sin_el = fmax(sin(elevation_rad[i]), 0.2);
      double variance_m2 = (0.8 / sin_el) * (0.8 / sin_el);
      weights[i] = (SidereonFdeRaimWeight){sat_ids[i], 1.0 / variance_m2};
  }
  ```
- Call `sidereon_araim` with `SidereonAraimGeometry`, `SidereonAraimIsm`, and
  `SidereonAraimIntegrityAllocation`; read `hpl_m`, `vpl_m`,
  `sigma_acc_h_m`, and `sigma_acc_v_m` through
  `sidereon_araim_result_summary`, then release the result with
  `sidereon_araim_result_free`. Effective range sigmas must lie in
  `[1e-30, 1e30]` m (`sigma_ura_m <= 1e30` m) with largest-to-smallest integrity
  and accuracy sigma ratios each at most `1e15`, no accuracy sigma may exceed the
  integrity sigma of its satellite, nominal biases `b_nom_m` in
  `[0, 1e30]` m, fault priors `0` or in `[1e-100, 1)`, and allocation
  probabilities `0` where allowed (not both `phmi_vert` and `phmi_hor` zero;
  `phmi_total > 0`; `p_emt == 0.0` defaults to `1e-5`) or in `[1e-100, 1)`.
  Violations return `SIDEREON_STATUS_INVALID_ARGUMENT` with
  `SIDEREON_ENGINE_ERROR_FAMILY_ARAIM` (`invalid_ism` or `invalid_allocation`).
  Results are exact for the given doubles and rounded once: `hpl_m` and `vpl_m`
  up, all other numbers to the nearest double.

## Smoke test

`tests/run_smoke.sh` builds the library, regenerates the header with cbindgen
0.29.4, compiles `tests/smoke.c`, and runs it on a committed crate-side SP3
fixture, asserting the binding reproduces the engine reference position
bit-exact:

    ./tests/run_smoke.sh

CI runs `tests/run_ci_smoke.sh` on Linux and macOS. The full run compares regenerated and
committed headers byte-for-byte, then compiles, links, and executes the focused
programs using only repository fixtures. In addition to the existing gates, the
script runs `fixed_policy_smoke` with no arguments,
`rinex_nav_clock_smoke` with `fixtures/nav/ESBC00DNK_R_20201770000_01D_MN.rnx`
and `fixtures/clk/synthetic_rinex_clock.clk`,
`rinex_rtk_dted_smoke` with the committed SP3, WTZR/WTZZ observation fixtures,
and `fixtures/dted/tiles`, and `format_contracts_smoke` with
`fixtures/antex/igs20_wettzell_trim.atx`.

On Linux, `python3 tests/install/test_install.py <work-directory> --all-subjects`
builds the archive once and links all three shared libraries from it. Each
selection runs the programs whose C functions it provides and tests installed
C and C++ consumers. Set `SIDEREON_CORE_FIXTURES` to
`crates/sidereon-core/tests/fixtures` in the engine checkout for the combined run.

The engine carries test cases that all its packages share, as JSON files in the
folder `interface` of `sidereon-core`. `tests/run_interface.sh cases` runs each
through the public header and compares every result bit for bit. What the C
interface does not offer yet is listed with the reason in
`interface/case-exceptions.tsv`; an entry that is no longer needed fails the run.
With case ids as further arguments it runs those cases and prints the results.
`SIDEREON_CORE_DIR` names another folder of the crate than that of the locked
dependency. A new call of the shared cases gets an adapter in
`tests/interface/adapters.h`.

`interface/coverage.tsv` says for every feature that the engine lists whether the
header offers it, by which names, and what is not available yet.
`tests/run_interface.sh check` compares the table with the header and with the
features of the engine. When a feature changes in the engine, the check names its
row until somebody has looked at it again; `python3 tests/check_interface.py
--accept FEATURE...` then takes over the new digest.

`interface/subjects.tsv` assigns each feature to a subject. A function listed
under several features is available with any of them. `interface/support.tsv`
assigns the C helpers, including handle accessors and release functions.
`python3 tests/check_interface.py --lib-dir <prefix>/lib --subjects orbits`
checks the selected shared library and the full archive against these lists.

The smoke scripts compile with `-ffp-contract=off`, so C arithmetic that
forms an input the tests compare against engine output (the WTZR antenna
reference point, for one) rounds each operation separately, as Rust does.

## Reference data

Generated reference values use the published Sidereon engine 4.19.0.
The smoke checks pin Klobuchar and IONEX delays to RTKLIB demo5, a default
J2 propagation arc to Orekit 13.1.10 and Hipparchus 4.0.3, and Doppler
range rates and shifts to Skyfield 1.54. SciPy supplies trust-region
reference results, and CSPICE supplies ephemeris states. Initial orbit
determination, Lambert transfers, and two-body element conversions return the
double nearest to the exact result of the published equations and are compared
with Orekit and high-precision arithmetic.

## Numerical API

The checked geometry function `sidereon_try_dop_rtklib` distinguishes invalid
angles, too few satellites and singular geometry. Equal elevations leave
height and clock inseparable, and all azimuths at zenith describe one
direction. Ocean loading defaults to
HARDISP. Use `sidereon_ocean_tide_loading_arg2` for ARG2.
`sidereon_geodesic_direct_detailed` and `sidereon_geodesic_inverse_detailed`
include auxiliary arc, reduced length and both geodesic scales.
`sidereon_try_find_leap_seconds`, `sidereon_utc_to_tai_jd` and
`sidereon_tai_to_utc_jd` require UTC on or after 1960-01-01. The two-part
conversions check UTC through JD 1,000,000,000 using both parts. The inverse
also limits the binary64 sum of the initial TAI date and each UTC estimate
to JD 1,000,000,000. A UTC date near the upper endpoint can convert to TAI
that exceeds this limit and returns `SIDEREON_STATUS_INVALID_ARGUMENT` on
inverse conversion.

Use `sidereon_ppp_filter_update` for column-major measurement updates.
If the innovation covariance is singular or a participating state's posterior
variance is negative, the call returns
`SIDEREON_STATUS_SOLVE` and leaves both the state and covariance unchanged.
The `negative_posterior_variance` error payload includes the zero-based state
index.
For static or kinematic baselines, configure `sidereon_relpos_options_default()`
with dynamics off, GLONASS mode Off or On and a base position. Call
`sidereon_rtklib_relpos_update` once per epoch on a `sidereon_rtklib_relpos_new`
handle. Read the solution, float state and column-major covariance before
the next update. Release with `sidereon_rtklib_relpos_free`.

`SidereonRinexSppOptionsV2.galileo_ionosphere` selects the model of the
navigation product (default: NeQuick-G where it states Galileo coefficients,
GPS Klobuchar otherwise), GPS Klobuchar or NeQuick-G for the V2 RINEX assembly and solve functions and
`sidereon_spp_inputs_from_rtcm_msm`. Supply a UTC label and J2000 receive
time per MSM constellation and epoch tag. Valid positive leap seconds are
accepted. Skipped UTC labels return `SIDEREON_STATUS_INVALID_ARGUMENT`.
Assembly groups messages by
reference station, constellation and tag in stream order. Use `sidereon_rinex_spp_inputs_galileo_nequick` to read the retained
coefficients, `sidereon_rinex_spp_inputs_epoch_inputs_v3` to extract a complete
`SidereonSppInputsV3` row (including Galileo NeQuick-G coefficients and
QZSS/troposphere model selectors), and `sidereon_rinex_spp_inputs_solve` to
apply them.

NeQuick-G returns the exact value of the published equations for the given
inputs, rounded once to the nearest double. One ray takes about 0.6 ms on an
Apple M4 core. `sidereon_nequick_g_stec_tecu_with_arithmetic`,
`sidereon_nequick_g_delay_m_with_arithmetic` and the solves ending in
`_with_nequick_g_arithmetic` take a `SidereonNequickGArithmetic` code.
`SIDEREON_NEQUICK_G_ARITHMETIC_FAST` is double arithmetic, about 0.1 ms per
ray. In a million random rays from the ground to navigation satellites the
largest error found was about 2e-12 relative and 3e-11 TECU. Rare special rays
have larger errors, up to 7e-3 relative and 0.5 TECU, where rounding makes the
adaptive integration choose other panels. These are the largest errors found,
not bounds. An unknown code returns `SIDEREON_STATUS_INVALID_ARGUMENT`. The
code has no effect where a solve does not evaluate NeQuick-G: without its
coefficients, without the ionosphere correction or with an SBAS grid.

Assembled inputs do not carry the arithmetic. State it again in
`sidereon_rinex_spp_inputs_solve_with_nequick_g_arithmetic`;
`sidereon_rinex_spp_inputs_solve` is exact.

`sidereon_rtcm_glonass_ephemeris_to_broadcast_record` combines a decoded RTCM
1020 message and its GPST reception epoch in seconds since J2000. It returns
the broadcast state in metres and seconds, with UTC reference time and
clock and group delays in seconds. The raw orbit, clock, age and accuracy
values must fit their RTCM field widths. Read conversion errors through
`sidereon_rtcm_last_error_info`.

| Area | Entry points and behavior |
| --- | --- |
| RTKLIB epochs, SP3, SPP, geometry, tides | `SidereonRtklibEpoch` (`sidereon_rtklib_epoch_{new,from_civil,checked_add_seconds,seconds_since}`), `sidereon_sp3_{position,transmit_state}_rtklib`, `sidereon_solve_rtklib` (`SidereonRtklibSppOptions`, `SidereonRtklibFaultExclusion`, `SidereonRtklibSppInputs`, `SidereonRtklibSppSolution` accessors, `SIDEREON_ENGINE_ERROR_FAMILY_RTKLIB_SPP`), `sidereon_azimuth_elevation_rtklib`, `sidereon_try_azimuth_elevation_rtklib` with typed DOP errors, `sidereon_dop_rtklib`, `sidereon_ocean_tide_loading_rtklib`. |
| ARAIM algorithm & mode statuses | `SidereonAraimAlgorithm` (`sidereon_araim_algorithm_default`), `sidereon_araim_with_algorithm`, `sidereon_araim_detailed`, `SidereonFaultModeStatus`, `SidereonAraimDetailedResult` (`_result`, `_mode_statuses`, `_equal`, `_free`), `sidereon_araim_result_equal`. The default two-pass WG-C Reference ADD v3.1 solver honors `max_fault_order`. `SIDEREON_ARAIM_ALGORITHM_MAAST_AUTOMATIC` derives the maximum fault order from event probabilities and the unmonitored-risk threshold (Milestone 3 Report Annex A). |
| NRLMSISE-00 neutral atmosphere | `SidereonAtmosphereInput` (`sidereon_atmosphere_input_default`), `sidereon_atmosphere_nrlmsise00`. The default leaves `f107`, `f107a` and `ap` as NaN: state the values of the day, or those of `sidereon_atmosphere_reference_indices` for a quiet Sun. Setting `has_ap_array = true` evaluates 3-hour Ap-history forcing using `ap_array` instead of daily scalar `ap`. Requires `doy` in `1..=366`, `alt_km` in `[0, 1000]` km, `lat_deg` in `[-90, 90]` deg, and finite nonnegative `f107`, `f107a`, `ap`, and (when `has_ap_array` is true) `ap_array` entries; violations return `SIDEREON_STATUS_INVALID_ARGUMENT` with `SIDEREON_ENGINE_ERROR_FAMILY_ATMOSPHERE` (`out_of_domain` or `non_finite_input`; `missing_ap_array` belongs to the error family schema but is not triggerable through `sidereon_atmosphere_nrlmsise00` because `has_ap_array` always pairs Ap-history mode with `ap_array`). |
| Chi-square quantiles | `sidereon_chi2_{inv,isf}_{accurate,cephes}` for explicit compensated extreme-tail or Cephes quantiles. The default uses Cephes with a compensated fallback for non-finite arithmetic. |
| GNSS attitude & turn caches | `SidereonTurnTiming` (`sidereon_turn_timing_default`), `sidereon_gnss_attitude_law_galileo_iov_yaw_rate`, `sidereon_gnss_attitude_with_turn_timing`, `sidereon_gnss_attitude_batch`, `sidereon_gnss_attitude_batch_with_turn_timing`, `SidereonGnssAttitudeEvaluation`, stateful `SidereonGnssAttitudeProvider` (`_new`, `_law`, `_clear_cache`, `_attitude`, `_evaluation`, `_attitude_batch`, `_evaluation_batch`, `_free`), and stateful `SidereonOrekitGnssAttitudeProvider` (`_new`, `_attitude`, `_attitude_batch`, `_free`). Geometric timing remains the default. Yaw and body axes in nominal mode follow Orekit's rotation. |
| Orekit eclipse & SRP | `sidereon_orekit_{earth,moon,earth_moon}_lighting_ratio_m`, `sidereon_orekit_earth_moon_shadow_fraction_m`, `sidereon_solar_radiation_pressure_with_pressure_and_spacecraft`, `sidereon_solar_radiation_pressure_acceleration_with_orekit_eclipse_m`. |
| Frames & IAU 2006 rotation | `sidereon_frame_{gcrs_to_mean_of_date,mean_of_date_to_gcrs}_vector`, `sidereon_frame_itrs_to_topocentric_skyfield`, `SidereonIau2006Rotation` (`_new`, `_from_utc`, `_gcrs_to_cirs_matrix`, `_cirs_to_itrs_matrix`, `_to_itrs`, `_to_gcrs`, `_free`), `sidereon_iers2010_earth_orientation_provider_itrf_to_gcrf_position_m_at_{utc_mjd,tdb_seconds}`, `sidereon_earth_orientation_itrf_to_gcrf_position_m`. |
| Brouwer–Lyddane Orekit terms & SI gravity | `sidereon_brouwer_lyddane_{mean_elements,osculating_elements,propagator_new,propagator_from_mean_elements}_with_orekit_terms`, `sidereon_spherical_harmonic_gravity_body_fixed_perturbation_at_si`. |
| Orbit scoring | `sidereon_tnw_components`, `sidereon_score_orbit_with_earth_orientation` with a live IERS 2010 provider, `sidereon_score_orbit_with_hermite_reference` for the Earth-fixed triad, and `earth_orientation` mapping under `SIDEREON_ENGINE_ERROR_FAMILY_ORBIT_SCORE`. Default inertial `sidereon_score_orbit` uses Hermite reference interpolation through up to 11 records and GCRF QSW projection. |
| Integration method, V2 fits & formal covariance | `SidereonIntegrationMethod`, `SidereonIntegratorOptionsV2`, `sidereon_propagate_state_with_method`, `sidereon_propagate_state_with_dense_output_and_method`, `sidereon_propagate_variational_v2`, `SidereonNormalizedQrOptions`, `SidereonOrbitParameterEstimator`, `SidereonOrbitParameterFitOptionsV2`, `sidereon_fit_{inertial,sp3_ecef}_orbit_parameters{_with_validity,}_v2`, `SidereonFormalOrbitParameterFit` and `*_with_formal_covariance{,_and_validity}` entry points; `SidereonOrbitFitEstimator`, `SidereonTrustRegionSolve`, `SidereonOrbitFitOptionsV2` (`sidereon_orbit_fit_options_v2_{init,trust_region}`), and `sidereon_fit_{sp3_precise_orbit,sp3_ecef_precise_orbit,sp3_ecef_precise_orbits,all_sp3_ecef_precise_orbits,precise_ephemeris_sample_orbit}_v2`. |
| Ephemeris time scales & split-epoch velocity | `sidereon_{broadcast,sp3_source,precise_interpolant,precise_artifact_source,sbas,ssr}_query_time_scale`, `sidereon_{broadcast,sp3}_rinex_spp_receive_time_scale`, `undefined_receive_time` under `SIDEREON_ENGINE_ERROR_FAMILY_RINEX_SPP`, `sidereon_{broadcast,sp3,precise_interpolant,precise_ephemeris_samples,precise_artifact_source,sbas,ssr}_velocity_selected_at_epoch_query`, and `sidereon_broadcast_record_velocity_at_epoch_queries`. |
| Reduced orbits | `sidereon_reduced_orbit_fit_gcrs_trust_region`, `sidereon_reduced_orbit_position_velocity_gcrs_at_offset`. |

The default normalized-QR Gauss–Newton fit uses DP853 and agrees with
Orekit 13.1.10's `BatchLSEstimator` on reference fits with the same force
models and ephemerides. The summary's `iterations` counts Gauss–Newton steps,
and `max_iterations` defaults to 40.
`sidereon_formal_orbit_parameter_fit_evaluations` returns a
`SidereonOptionalOrbitCount` holding Orekit's evaluation count, including the
seed, for normalized-QR fits. The count is absent for column-scaled fits.

Initialized propagation settings use `SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC`.
Select `SIDEREON_PROPAGATION_INTEGRATOR_DP54` (0) for DP54 propagation.
The V2 integration initializer sets `integrator` to Automatic and leaves
`has_method` false, so assigning a different `integrator` selects that method
for variational propagation.
The default `SIDEREON_INTEGRATION_METHOD_AUTOMATIC` uses DP853 for adaptive
state and variational propagation, RK4 for fixed steps, and the estimator
default for fits. Select DP54 for a reusable dense handle. Explicit DP853 dense
requests return a typed invalid-argument error. For either estimator, set
`integrator_options.has_method` to true to use
`integrator_options.method`. Otherwise, the legacy `integrator` value
`SIDEREON_PROPAGATION_INTEGRATOR_RK4` selects RK4, `SIDEREON_PROPAGATION_INTEGRATOR_DP54` selects DP54, and
`SIDEREON_PROPAGATION_INTEGRATOR_AUTOMATIC` selects the estimator's
default (DP853 for normalized QR and DP54 for column-scaled).
To select the 4.2.0 algorithm, use the column-scaled estimator,
`sidereon_integrator_options_v2_default()`, and `max_iterations = 25`.

Default SPP uses RTKLIB demo5 `estpos` iteration; reduced-orbit fits and SPP
trust-region stages use an unbounded trust-region reflective solver with
Reference BLAS/LAPACK 3.12.1. Its default step is that of MINPACK's `lmpar`
(`SIDEREON_TRUST_REGION_SUBPROBLEM_MINPACK_LMPAR`). SciPy's step, the default
of 4.7.0, is `SIDEREON_TRUST_REGION_SUBPROBLEM_SCI_PY`: state it in the
`subproblem` argument of the `_with_subproblem` functions (static positions,
TLE, broadcast ephemeris, source location and geodetic trajectory fits) or in
`SidereonTrlsSolveOptionsV1`. The single-epoch solves,
`sidereon_solve_static_reference_station_rinex` and its `_v2` form, and the
reduced-orbit fits have no option for it.

## 4.8.0 API

| Area | Entry points and behavior |
| --- | --- |
| Defaults | The init functions, and the functions without an option, use the engine's defaults, and 40 more option structs have an init function. The changelog lists each changed default with its former value. `sidereon_spp_validation_options_none` gives limits that accept every solution. |
| Time conversions | `sidereon_instant_from_*`, `sidereon_instant_to_*`, `sidereon_normalize_*_split` and `sidereon_timescales_from_utc_unix_*` convert between Unix counts, calendar fields, split Julian dates, GNSS weeks and J2000 seconds. |
| Product downloads and cache | `sidereon_product_request_target`, `sidereon_resolve_product_redirect`, `sidereon_catalog_source_action` and `sidereon_common_issue_plan_*` make the decisions of a fetch for callers with their own transport. The exact product cache needs Linux or macOS. `sidereon_exact_cache_flight_*` and `sidereon_exact_cache_prune` open and prune it. |
| Positioning | `sidereon_solve_with_fallback_v2` takes the complete inputs for the precise and the broadcast solve. `sidereon_spp_inputs_init_for_sbas` prepares an SBAS solve, and `sidereon_solve_static_reference_station_rinex_v2` takes a policy for its code solves. |
| PPP | `sidereon_solve_ppp_{float,fixed}_v3`, `sidereon_solve_ppp_float_epoch_v2` and `sidereon_solve_ppp_auto_init_{float,fixed}_v2` take the tables of a `SidereonPppCorrectionLookup`. `SidereonPppAutoInitOptionsV2` sets the policy and troposphere of the code solves that start a PPP solve. |
| RTK | `sidereon_solve_rtk_arc_v3` and `sidereon_solve_static_rtk_arc_v3` take the least number of epochs of an ambiguity part. `sidereon_solve_wide_lane_fixed_rinex_rtk_baseline_with_options` chooses the cycle-slip policy. |
| Trust-region step | The `_with_subproblem` functions take a `SidereonTrustRegionSubproblem`; `sidereon_trust_region_subproblem_default` gives the engine's default. |
| Precise orbits and Earth data | `sidereon_*_set_extrapolation` allows predictions outside the records. `sidereon_sp3_continuity_{report,verdict}_json_v2` take a tolerance that follows the orbit, `sidereon_igs_erp_to_iers2010_provider_with_policy` states what a blank field means, and `sidereon_coarse_geoid_undulation*` read the 30-degree geoid grid. |

## 4.7.0 API

| Area | Entry points and behavior |
| --- | --- |
| Terrain, geoid and geodesics | `sidereon_terrain_horizon_*`, `sidereon_horizon_mask_*`, `sidereon_geoid_grid_*`, `sidereon_geodesic_ellipsoid_*` and `sidereon_geodesic_polygon_*` compute horizon masks, read regional geoid grids and measure polygons on custom ellipsoids. |
| Frames and Earth orientation | `sidereon_frame_catalog_plate_*`, `sidereon_frame_catalog_transform_between_epochs`, `sidereon_igs_erp_*`, `sidereon_eop_*` and `sidereon_timescales_from_scale_with_eop` apply plate motion models and read Earth orientation and leap-second files. |
| Almanacs and split Julian dates | `sidereon_gnss_almanac_*` reads SEM and YUMA files. `sidereon_almanac_*_jd` finds eclipses, Moon phases and seasons in TT or TDB. |
| Navigation messages | `SidereonModernNavMessage`, `SidereonModernBroadcastRecord`, `sidereon_broadcast_ephemeris_set_options_v1` and `sidereon_broadcast_beidou_*` read, write and select BeiDou-3 CNAV and NavIC L1 records. `sidereon_nmea_parse_message` and `sidereon_nmea_write_{vtg,gst}` extend NMEA. |
| Positioning | `SidereonSppInputsV3` is accepted by the batch, DGNSS, exact-epoch, Doppler and static solvers, and `SidereonRinexSppOptionsV3` selects signals and satellites. `SidereonNequickGArithmetic` chooses exact or fast NeQuick-G arithmetic. |
| Ionosphere and troposphere | `sidereon_ionex_slant_delay*_v2` take a receiver height, `SidereonEmissionMediaOptionsV2` and `SidereonMediaPredictOptionsV1` add media corrections, and `SidereonZwdProfile` scales the zenith wet delay with altitude. |
| Orbit fits and satellite events | `SidereonOrbitFitOptionsV3`, `sidereon_fit_*_v3`, `sidereon_sp3_orbit_events_v2` and `sidereon_space_weather_table_with_policy` configure geometry thresholds and space weather. |
| Passes and conjunctions | `sidereon_tle_find_exact_passes`, `sidereon_exact_pass_list_*`, `sidereon_screen_tca_catalog` and `SidereonTcaPcOptionsV2` keep full-precision epochs and screen catalogs. |
| Least squares and integers | `sidereon_lsq_linear_bvls`, `sidereon_nnls`, `sidereon_solve_dense_qp`, `sidereon_solve_data_problem_with_options` and `sidereon_lambda_ils_search_with_options` solve bounded and quadratic problems and set search budgets. |

## 4.6.0 API

| Area | Entry points and behavior |
| --- | --- |
| IGS satellite metadata | `sidereon_satellite_metadata_parse`, `sidereon_satellite_metadata_*`, `sidereon_constellation_from_sat_metadata_at`, `sidereon_constellation_merge_sat_metadata_at`, and `sidereon_dated_catalog_to_constellation` expose SINEX satellite metadata parsing, dated SVN/PRN/reassignment queries, and dated constellation catalogs. |
| Broadcast ephemeris fitting | `sidereon_fit_broadcast_ephemeris`, `sidereon_broadcast_record_fit_accuracy`, and `sidereon_quantize_broadcast_record` fit and quantize GPS LNAV and CNAV parameter sets against any `SidereonEphemerisSourceRef`. |
| Eclipse and yaw-turn seasons | `sidereon_eclipse_seasons`, `sidereon_eclipse_season_gnss_turn_seasons`, `sidereon_eclipse_season_geometry`, `sidereon_eclipse_season_gnss_turn_limits`, and `sidereon_eclipse_season_constellation_{serial,parallel}` compute eclipse seasons, shadow passes, and GNSS yaw-turn seasons. |
| Prediction quality | `sidereon_prediction_quality_assess`, `sidereon_prediction_quality_continuity`, `sidereon_prediction_span_*`, and `sidereon_receiver_grid_*` evaluate orbit, clock, SISRE, and line-of-sight errors over an Earth-fixed receiver grid. |
| Satellite events | `sidereon_sp3_orbit_events`, `sidereon_sp3_orbit_events_v2` (`SidereonGapFitOptionsV2`, `SidereonSp3OrbitEventOptionsV2`), `sidereon_sp3_orbit_events_v3` (`SidereonSp3OrbitResidualTolerance`), `sidereon_sp3_clock_events`, `sidereon_clock_series_jumps`, `sidereon_broadcast_events`, `sidereon_satellite_event_report_*`, `sidereon_satellite_timeline_*`, `sidereon_satellite_event_*`, and `sidereon_post_event_broadcast_seed` detect maneuvers, clock jumps, and broadcast outages, split event-free fit arcs, combine reports, and seed post-event broadcast states. |
| Polymorphic ephemeris & GNSS solvers | `SidereonEphemerisSourceRef`, `sidereon_*_position_optional_clock_selected_at_j2000_s`, `sidereon_geometry_quality_classify`, `SidereonSbasIonoGrid` (`SidereonSbasIgpV2`), `SidereonSppInputsV3`, `sidereon_solve_spp_v3`, `SidereonSppBatchInputV3`, `sidereon_spp_batch_input_v3_init`, `sidereon_solve_spp_batch_v3_serial`, `sidereon_rinex_spp_inputs_epoch_inputs_v3`, `sidereon_{fde,robust_fde}_solve_*_v2`/`_with_source`, `sidereon_solve_ppp_auto_init_{float,fixed}_with_source{,_and_strategy}`, `sidereon_{spp_inputs,solve_spp}_from_rinex_obs_with_source{,_and_models,_v2,_v3}`, and `sidereon_solve_wide_lane_fixed_rtk_arc{,_v2}` (Static and Sequential branches). |
| Galileo HAS, integrity, frame, tolerances, orbit fit | `sidereon_has_*`, `sidereon_ssr_store_ingest_has_mt1{,_with_report}`, `sidereon_integrity_*`, `sidereon_frame_geocentric_{up,east,neu_basis}`, `sidereon_tolerances`, and the remaining `sidereon_fit_*` precise-orbit entry points. |

## 4.2.0 API

| Area | Entry points and behavior |
| --- | --- |
| Continuous numerical propagation | `sidereon_propagate_state_with_dense_output` returns an owned DP5(4) interpolant. `sidereon_dense_output_coverage_tdb_seconds` reports its inclusive endpoints in chronological order in TDB seconds past J2000, with `has_coverage` false for an empty interpolant. |

## 4.1.0 API

| Area | Entry points and behavior |
| --- | --- |
| Batched TLE ground tracks | `sidereon_tle_batch_ground_tracks`, `sidereon_tle_batch_ground_tracks_shape`, `sidereon_tle_batch_ground_tracks_values`, and `sidereon_tle_batch_ground_tracks_free` compute satellite-major WGS84 sub-satellite points across a shared epoch grid via `ground_track_batch_serial` / `ground_track_batch_parallel`. |
| Constellation ground tracks | `sidereon_satellite_constellation_ground_tracks` delegates to `ground_track_batch_parallel` instead of looping per satellite, preserving fleet ordering and per-satellite errors. |
| Out-of-range UTC instants | Instants outside UTC years 0 through 9999 return typed invalid-datetime errors (`field: "datetime"`, `reason: "invalid UTC instant"`) across pass search, coverage grids, batch look angles/ground tracks, `sidereon_sun_moon_ecef*`, almanac, transit, rise/set, and body observation. |

## 4.0.0 API

| Area | Entry points and behavior |
| --- | --- |
| Coverage | `sidereon_coverage_grid_try_visible_mask`, `sidereon_coverage_grid_try_access_counts`; legacy helpers are deprecated. |
| Quality | `sidereon_chi2_isf` accepts a survival probability directly. |
| ARAIM | `sidereon_araim_satellite_ism_model_add_v3_0` selects the ADD v3.0 model. |
| PPP RAIM | `sidereon_ppp_raim_protection_levels_with_weights` returns Brown fault protection; `sidereon_ppp_raim_fault_free_accuracy_bounds` returns fault-free bounds. |
| PPP variance | Float and fixed solution `posterior_variance_factor_estimated` accessors distinguish residual estimates from a-priori scale. |
| Receiver geometry | `sidereon_spp_solution_rtklib_single_clock_dop` returns shared-clock DOP. |
| RTK arcs | Per-epoch masked-satellite, reference-satellite, and released-hold accessors; static arcs expose mask convergence. |
| Fusion | Separate loose EKF, tight EKF, and UKF gate settings; inactive-kind, invalid, and conflicting settings return typed refusals. |

The checked coverage helpers reject non-finite thresholds; the legacy grid helpers
are deprecated. `sidereon_chi2_isf` takes a false-alarm tail probability directly.
PPP weighted protection levels use inverse-sigma weights; fault-free accuracy
bounds are a separate quantity. Solution validation can opt into a GDOP ceiling.
Fusion configuration can enable joint EKF or UKF gates, whose statistic, degrees
of freedom, threshold, probability, and verdict appear in the update report.
RTK arc epoch metadata and accessors report mask convergence, selected references,
masked satellites, and released holds.

Version 4.0.0 changes the layouts of `SidereonSppValidationOptions`,
`SidereonSolutionValidationOptions`, `SidereonFusionFilterConfig`,
`SidereonFusionUpdate`, and `SidereonRtkArcEpochMetadata`; applications must
recompile against the matching generated header and library.

PPP RAIM FDE reports `SIDEREON_PPP_RAIM_FDE_STATUS_UNTESTED` when there is no
redundancy. Structured PPP RAIM errors distinguish `unsupported_noncentrality`,
`unsupported_dof` (with `dof` and `max`), and `numerical_protection_level`.
ARAIM reports `unsupported_constellation` with its numeric `system`; solution
validation reports `degenerate_geometry_gdop` with `gdop`; FDE also reports the configured `max_gdop` ceiling. SPP and static
positioning report non-finite and non-positive pseudoranges using distinct
rejection codes. RTK update errors retain `missing_ambiguity_column` and the
`state.fixed_cycles` missing-input details in their structured error payloads.
