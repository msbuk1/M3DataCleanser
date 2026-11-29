# Slice 4 — Mapping and validation

**Date:** 2026-11-29
**Branch:** `prototype/cleansing-plan`
**Status:** local implementation, installer, and app flow verified; clean-VM checks are tracked below.

## Delivered

### Target contract

- The six template contracts load with MI program/transaction, keys, fields, lengths, types, required flags, defaults, target code tables, and the `autonumber`/`legacy_map` metadata.
- `contract_hash` makes validation stale when the contract changes.
- Offline metadata is labelled **template** in the API and UI. Live MI metadata arrives in Slice 6; this snapshot cannot approve or upload.
- Tests assert item defaults (`STAT=20`, `RESP=MIG`, etc.) never leak into CRS/PDS targets.

### Mapping

- `Mapping` is a project file at `<project>/mappings/<target-run-id>.json`, target field -> source column, with a version and notes.
- Auto-suggestion uses exact fields, entity-aware legacy aliases, and contains matching. It never blocks manual correction.
- Save validates the target field and source column, rejects empty mappings, and moves the run to `in-progress`.
- Required fields with target defaults are shown as defaulted, not as missing source mappings.
- The prepared table contains only mapped fields plus target defaults, company/division context, and customer identity fields. Unmapped optional fields are omitted.

### Company and division context

- The project stores one offline company (`CONO`); each target run stores its division (`DIVI`).
- Missing context is a blocking `missing_context` issue during offline validation.
- Changing context makes the stored validation stale.
- The mapping panel captures company and division and saves them per project/run.
- `CONO` and `DIVI` are context-only. They are never auto-suggested or saved as
  source mappings, and the source column cannot override the project/run values.

### Customer identity

- Project policy modes: `explicit` (default), `direct`, and `sequence`.
- `YREF` carries the selected legacy customer number; `ALCU` mirrors the first 10 characters.
- `direct` uses the legacy number as `CUNO`.
- `sequence` assigns deterministic `CUNO` values and persists them in `<project>/customer-sequence.json`, keyed by legacy number. Re-running the same source does not renumber.
- `explicit` uses the mapped `CUNO`; missing `CUNO` is blocking.
- The mapping panel exposes the policy, legacy column, sequence start, and prefix.

### Validation

- `validation.rs` prepares the mapped table, fills defaults/context/identity, and writes:
  - `<project>/validation/<run>/clean.parquet`;
  - `<project>/validation/<run>/issues.parquet`;
  - `<project>/validation/<run>/summary.json`.
- Issue kinds: `missing_column`, `mandatory_blank`, `too_long`, `bad_format`, `duplicate_key`, `bad_code`, `missing_context`, plus email validation.
- Keys from the real target templates are checked for spaces and duplicates (single and composite keys).
- Target code tables are enforced per target; alias meanings are included in messages (`USA means US`, `FRANCE means FR; FR not in code_tables`).
- Validation issues preserve `src_row`, target id, field, before value, message, and severity.
- The run becomes `blocked` when any error exists, otherwise `validated`.
- Staleness compares source hash, plan version, mapping version, contract hash, company, division, and customer policy.

### Reference

- The Reference surface now shows the read-only MI target contract for any of the six targets, with field search, length, required/key flags, defaults, and code-table values.
- The mapping field inspector links directly to the matching Reference contract/field.

### Export

- `M3_READY_<stem>.csv`: cleaned, prepared target fields only, without `src_row`.
- `ERRORS_<stem>.xlsx`:
  - `ERRORS` sheet with the legacy seven columns (`row, field, issue, value, stage, severity, target`);
  - `Audit` sheet with validation issues and recipe changes/dedupes, before/after, step id, source hash, plan/mapping versions, company/division, and metadata source.
- `MAPPING_<stem>.json` and `PLAN_<stem>.json` snapshots are written beside the export.
- Review export is allowed with error-severity issues; the result still reports `blocking: true`.

## Verification

- `python -m pytest`: **128 passed**, including the new openpyxl assertion that the Audit sheet keeps raw recipe `before` values.
- `cargo test --manifest-path src-tauri/Cargo.toml`: **56 passed**, including the new project-context ownership test.
- `npm.cmd run check`: **0 errors, 0 warnings**.
- `npm.cmd run build`: passes.
- `git diff --check`: clean.

### Real Tauri flow through WebView2

- Created a project with MMS200 Basic and CRS610; one source each.
- MMS200 Basic:
  - mapping suggestion produced `ITNO→ITNO`, `ITDS→ITEM_DESCRIPTION`, `UNMS→UOM`, `ITTY→ITEM_TYPE`;
  - defaults filled `STAT/RESP/MABU/PRVG`; project company `001` and division `001` filled `CONO/DIVI`;
  - validation found 5 errors: a missing description, key spaces, two duplicate key rows, and an invalid UoM;
  - summary: 4 rows, 9 prepared fields, 8/8 required, blocking;
  - exported ready CSV, ERRORS workbook, Audit sheet, MAPPING and PLAN snapshots.
- CRS610:
  - direct identity produced `CUNO=LEG001/LEG002`, `YREF=LEG001/LEG002`, `ALCU=LEG001/LEG002`;
  - invalid MAIL produced one blocking email issue;
  - sequence policy assigned `C000000100`/`C000000101`, and a second validation reused the same assignments;
  - missing context, explicit CUNO, alias code messages, and key checks are covered by Rust tests.
- Exported Audit cells preserve raw before values such as `"  A001  "` (verified with openpyxl).
- The recipe issue Parquet is written with PyArrow so raw leading/trailing
  spaces survive; pandas/null-value handling previously stripped them. The app
  plan cache and a direct sidecar apply now both keep `"  A001  " → "A001"`, and
  `tests/test_export.py` asserts the workbook cell.
- Reference contract table and contextual field link open from the mapping panel.

### Installer

- Artifact: `src-tauri/target/release/bundle/nsis/M3 Migration Workbench_0.1.0_x64-setup.exe`
- Size: 68,691,466 bytes (65.51 MiB)
- SHA-256: `66D0CAFF4162581856E5863470854DF8237EBA7FB16607BBE07B6793EEA1D9C8`
- Bundled sidecar: 63,584,996 bytes (60.64 MiB), written 2026-11-29 by the PyArrow issue-write fix.
- `scripts/smoke-installed.ps1` passed: silent install, installed sidecar ping/read/apply/export, `M3_READY_items.csv` and `ERRORS_items.xlsx` written, installed app window ready, silent uninstall.
- Supersedes the Slice 3 installer (`87029D52…6FB9B38`).

## Pending

- Live MI metadata in Slice 6; the template snapshot remains test/offline context and cannot approve or upload.
- The actual approval gate and warning acknowledgement are Slice 8. Slice 4 reports `blocking` and allows review export.
- A single shared Rust/Python golden comparison for validation issues and ERRORS is not built yet; Rust has per-kind tests and Python has export tests, while recipe parity remains covered from Slice 3.
- Native folder-picker click-through for the review export; the command/export path is exercised.
- Clean Windows VM and WebView2-absent checks remain in Slice 10.
- Cross-target orphan checks and load-order dependencies belong to Slice 5.

## Next

Slice 5 — migration set and cross-target checks:

- target runs in load order with dependencies and staleness;
- MMS200 Basic→Fac→Whs and PDS001 parent/child checks;
- explicit include/remove/replace and re-approval rules;
- migration-set canvas and cross-check evidence.
