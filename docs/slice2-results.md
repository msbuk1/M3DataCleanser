# Slice 2 — Source intake and initial profile

**Date:** 2026-11-29  
**Branch:** `prototype/cleansing-plan` (uncommitted working tree)  
**Status:** local implementation, app flow, and installer verified; native file-picker click-through and clean-VM checks are tracked below.

## Delivered

### Adapter: CSV and XLSX as text

- CSV encodings: UTF-8 with BOM, CP1252, and Latin-1. Delimiters: comma, semicolon, tab, and pipe; the sniffer is preferred, then candidates are scored by parsed column count.
- XLSX/XLSM first sheet through `openpyxl`. Formulas are not executed; cells with uncached formulas read as empty text.
- Headers are read with `header=None` first, so duplicate headers survive and are disambiguated as `NAME`, `NAME__1`, … instead of pandas’ `NAME.1`.
- A source header named `src_row` is renamed to `SRC_ROW__1`; the canonical `src_row` stays reserved.
- Values are kept as raw strings. The loader does not trim whitespace or coerce numbers/dates before profile and preview.
- Fully empty data rows are skipped, but `src_row` keeps the original zero-based position, so gaps survive.
- Fully empty columns are retained and reported as findings. A trailing delimiter therefore appears as `UNNAMED` rather than silently disappearing.
- Leading zeros, accents, spaces, and duplicate values survive the Parquet round-trip.

### Rust profile and findings

- `src-tauri/src/profile.rs` computes a per-column profile and table summary:
  - rows loaded, raw data rows, empty rows skipped;
  - column count, empty columns, missing values;
  - distinct values, duplicate rows, repeated non-blank values;
  - leading/trailing whitespace;
  - case collisions (values that differ only by letter case);
  - min/max character length;
  - top three collapsed value patterns (for example `A9`, `999`, `a`);
  - up to three samples per column.
- Missing values use the legacy vocabulary: blank, `UNKNOWN`, `N/A`, `NA`, `-`, `?`, `NONE`, `NULL`, `NAN`, `NAN.`, `TBD`, `TODO`.
- Findings are generated for empty columns, mostly missing columns, whitespace, case collisions, repeated values, empty rows, and empty columns. Findings are sorted by severity and capped at 200.

### Source lifecycle

- `SourceRef` now records canonical path, SHA-256, size, modification time, kept rows, raw rows, column count, source type, encoding, delimiter, and sheet.
- The manifest stores the readable path; file operations use the Windows extended-length (`\\?\`) form so long paths and UNC shares work.
- The source file is never copied or modified. A canonical Parquet table is cached under the app cache by canonical-version and SHA-256, with the profile JSON beside it. Bumping the canonical version forces a reload instead of reusing a table written by an older adapter.
- Source commands:
  - `source_link` — hash, adapt, profile, persist, and return the project snapshot plus profile;
  - `source_profile` — recompute/load the cached profile for the current source;
  - `source_page` — return one page, capped at 500 rows, from the Parquet table;
  - `source_status` — hash one source and report `ok`, `stale`, `missing`, or `error`;
  - `source_unlink` — clear the source and reset the run to `not-started`;
  - `project_source_check` — recheck every linked source and mark changed/missing runs `stale`.
- Relinking always replaces the hash and status. A stale or missing source blocks profile and preview until it is relinked.

### Workbench UI

- Each target card now has **Add source**, **Open source**, or **Review source**.
- The source panel shows source path, short hash, type/encoding, size, modified time, and summary cards.
- Three views:
  - **Findings** — severity, column, count, and message;
  - **Columns** — missing %, distinct, repeated, whitespace, case collisions, length range, patterns, and samples;
  - **Preview** — 50-row pages with `src_row` first and horizontal scrolling for wide targets.
- Leading/trailing whitespace is rendered with `␣` markers so raw values are visible.
- A stale or missing source shows one warning with a **Relink source** action; the cached table is intentionally not rendered.
- The project header and target cards show source state, and a changed source is marked **Source changed**.

### Sidecar

- `openpyxl` is bundled explicitly; PySide6, PyQt5, and PyQt6 are excluded from the adapter build.
- Sidecar size: **60.62 MiB** (63,566,488 bytes).
- Archive inspection: **177** `openpyxl` entries, **0** PySide/Qt entries, pandas/pyarrow present.
- Direct sidecar protocol smoke: ping, CSV read, XLSX read, and multi-request framing pass. The Rust worker buffers stdout by line, so a reply split across process chunks is still matched.

## Verification

- `python -m pytest`: **119 passed**.
- `cargo test --manifest-path src-tauri/Cargo.toml`: **28 passed**.
- `npm.cmd run check`: **0 errors, 0 warnings**.
- `npm.cmd run build`: passes.

### Real Tauri flow through WebView2

- Created a fresh project and added all six targets.
- Linked a CP1252 semicolon CSV with duplicate headers, whitespace, mixed case, a duplicate value, an empty row, and a trailing empty column:
  - 5 rows loaded from 6 raw data rows;
  - 6 columns including the empty `UNNAMED` column;
  - `src_row` page values `[0, 1, 2, 4, 5]`;
  - findings included empty rows, empty columns, whitespace, case collision, and duplicate values.
- Changed the source, ran `project_source_check`:
  - status became `stale`;
  - the run status became `stale`;
  - `source_profile` refused with “changed since it was linked”;
  - the UI showed one warning and the relink action.
- Relinked the changed source, then confirmed `ok` and `in-progress`.
- Linked an XLSX with a date, decimal, leading zero, accent, empty row, and blank formula cells:
  - 3 rows loaded from 4 raw data rows;
  - `src_row` values `[0, 1, 3]`;
  - dates read as `2024-01-02 00:00:00`, decimals as `123.45` / `0.1`, leading zeros retained;
  - formula cells were empty, not calculated.
- Linked a 10,000-row CSV:
  - link + profile + first page: **183 ms** with the sidecar warm;
  - page at offset 9,950 returned 50 rows and `total_rows: 10000`;
  - UI paging moved from “Rows 1–50 of 10,000” to “Rows 51–100 of 10,000”.

### Installer

| Artifact | Size | SHA-256 |
|---|---:|---|
| `M3 Migration Workbench_0.1.0_x64-setup.exe` | 64.65 MiB | `2E1CF2462A7903CCC37FAD008283AC3F4C75D5A3CFA7E012863CEB6DDD473007` |
| `m3-data-cleanser.exe` | 18.66 MiB | `C6E2C3F1B944475D3AE2CC501096B110C6E1E6CF82C36B581EDD06726D9F64B5` |
| `data-cleanser.exe` (sidecar) | 60.62 MiB | `EBB28610A79A39396EDE3755F417DB3828FA6DF39812FE30329E03D79FC1FE2A` |

`npm.cmd run bundle:smoke` passed:

- silent install under `%LOCALAPPDATA%\M3 Migration Workbench`;
- installed sidecar answered `ping` and read the bundled `items.csv` into Parquet;
- window title `M3 Migration Workbench`;
- bundled sample and target catalogue present;
- silent uninstall passed.

## Pending

- Native file-picker click-through for Add source / Relink. The dialogs use the same Tauri plugin path as the project folder picker; the commands were exercised directly.
- XLSX date display policy. Dates are currently stable pandas strings (`YYYY-MM-DD HH:MM:SS`); the original Excel number format is not retained.
- Header-row detection for workbooks or CSV extracts with title rows above the header.
- Sheet picker; Slice 2 reads the first sheet only.
- Shared golden fixture harness. Current adapter and profile tests generate their own fixtures; the cross-language golden suite starts before the remaining recipe work.
- Source-cache retention. Canonical Parquet and profile files are content-addressed and currently accumulate; explicit cache management belongs with Settings diagnostics.
- Clean Windows VM install and the WebView2-absent case remain in Slice 10.

## Next

Slice 3 — cleansing plan and conversion tables:

- ordered Rust plan steps with enable/disable, reorder, parameters, and version;
- the eight legacy recipes in the adapter, plus `truncate`, `pattern`, and `fill`;
- conversion tables with reference/custom sources, coverage, unmapped policy, and target-length blocking;
- pipeline and column-trace UI, plan save/load, and validation invalidation;
- golden fixture harness before porting more recipe behavior.
