# Slice 8 — Approval, generation, and evidence

**Date:** 2026-11-30
**Branch:** `prototype/cleansing-plan`
**Status:** locally implemented and verified live against the test project. Installer rebuild follows this document.

## Delivered

### EVS100 generation

- `approval.rs` reads the validated `clean.parquet`, drops `src_row`, and writes a deterministic EVS100 CSV.
- File name follows the M3 Data Import pattern: `M3MW-<target-slug>-<MIProgram>.<Transaction>.csv`.
  - Example: `M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv` (42 characters).
  - The free-name prefix is sanitized and truncated to keep the full name within 50 characters.
- The CSV uses:
  - the exact prepared MI field names as headers;
  - UTF-8 with no app metadata and no `src_row`;
  - comma separators with standard CSV quoting for commas, quotes, and newlines;
  - `yyyymmdd` date values (validation now rejects other date shapes);
  - `.` decimal values from the prepared table.
- Generation enforces the release ceilings: 10,000 rows and 10 MiB per file.
- Regenerating after an approval removes the approval record and returns the run
  to `validated` (or `blocked`), so the target card cannot keep showing an
  approval that no longer covers the file.

### Approval gate

The gate requires all of the following:

- a validation summary exists and is not stale;
- no blocking errors and no error-severity issues;
- the source file still matches its recorded SHA-256;
- the contract's metadata source is `mi` with a live snapshot ID;
- the project binding and validation company/division match the run;
- a generated file exists and its SHA-256/size match the generation record;
- the validation report hash, plan version, mapping version, and contract hash still match.

Template-only contracts may still be generated for review, but approval is blocked. Review export with errors remains available.

### Approval record

`evidence/<run_id>/approval.json` records:

- approver, authenticated ION user, timestamp, and note;
- host, tenant, company, and division;
- source SHA-256, plan version, mapping version, and contract hash;
- metadata source, snapshot ID, and fetch time;
- validation report SHA-256, validation timestamp, error/warning counts;
- generated file name, SHA-256, size, and row count;
- execution identity and trigger mode (`manual-evs100`).

Approval sets the target run to `approved` and saves the project manifest.

### Evidence

- Generation record: `evidence/<run_id>/generation.json`.
- Approval record: `evidence/<run_id>/approval.json`.
- Generated CSV: `evidence/<run_id>/M3MW-…csv`.
- Evidence export copies the CSV, `evidence.json`, `validation/summary.json`, and `validation/issues.parquet` to a chosen folder.
- `ApprovalPanel.svelte` shows validation, generation, approval, blockers, and the evidence path, with generate/approve/export actions.
- Target cards expose an **Approve** action and show the approved status.

## Live verification

Project: `Slice 6 tenant scope`, bound to company `750`, language `GB`; MMS200 run division `AAA`.

1. Validation passed with **0 errors, 0 warnings** and **live MI metadata** snapshot
   `1f1d6c939f1d2419867da98894c7d201469cf5a1e85a7ae80eea2c7a8e86ac2f`.
   - 2 rows, 9 mapped fields, 8/8 required fields mapped.
   - 3 advisory template differences; no blocking issues.
2. Generated `M3MW-MMS200-Basic-MMS200MI.AddItmBasic.csv`:
   - 2 rows, 114 bytes;
   - SHA-256 `f7c490c1ffb77796049462e1474b4b5f3aa583e508a8b90279706fe78832f220`;
   - headers `CONO,STAT,ITNO,ITDS,RESP,UNMS,ITTY,MABU,PRVG`;
   - rows keep leading zeros: `750,20,A001,Widget,MIG,PCS,10,1,01` and
     `750,20,A002,Gadget,MIG,KG,10,1,01`;
   - no `src_row` or app metadata.
3. Approved by **Pilot approval** with note `Slice 8 live check`.
   - `authenticated_as` is `null` because the approval was made without an active
     SSO session; the panel requires an approver name in that case.
   - `execution_identity` is `null`; `trigger_mode` is `manual-evs100`.
4. The approval record and generation record are present in the project evidence
   folder with matching hashes.

## Verification

- `cargo test --manifest-path src-tauri/Cargo.toml`: **105 passed**.
  - EVS100 filename, CSV quoting, `src_row` removal, date shape, approval gate
    matrix, stale generation/approval, evidence bundle, and path-safety tests.
- `npm run check`: **0 errors, 0 warnings**.
- `npm run build`: production build passes.
- Installer rebuilt and smoke-tested:
  - Artifact: `src-tauri/target/release/bundle/nsis/M3 Migration Workbench_0.1.0_x64-setup.exe`
  - Size: 69,807,954 bytes (66.57 MiB)
  - SHA-256: `B745457A581DA442E804DC643FF636F4157CD1950E4E296BA49176539B778A12`
  - Bundled sidecar unchanged at 63,584,996 bytes (60.64 MiB).
  - `scripts/smoke-installed.ps1` passed: silent install, installed sidecar
    ping/read/apply/export, installed app window ready, silent uninstall.

## Limits and follow-ups

- The approval gate uses the cached MI snapshot; it does not re-fetch metadata at
  approval time. Refresh and re-validate to update the snapshot.
- The generated CSV uses the prepared field set; optional fields that were never
  mapped or defaulted are omitted, which EVS100 accepts.
- Evidence export is covered by a unit test and the UI command; the live export
  dialog was not completed in this exercise.
- Upload, EVS100 option 20 handoff, and remote cleanup remain Slice 9.
- With interactive SSO, the upload will be attributed to the signed-in
  consultant unless a backend-service credential is supplied for Slice 9.
