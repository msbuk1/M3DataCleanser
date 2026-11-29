# Slice 5 — Migration set and cross-target checks

**Date:** 2026-11-29
**Branch:** `prototype/cleansing-plan`
**Status:** locally implemented and exercised through the running Tauri app; installer rebuild and smoke test are recorded below.

## Delivered

### Declared dependencies

- `TargetContract` now parses the template `cross_checks` array into
  `{parent, parent_keys, child_keys}`.
- The parent filename is normalized to a target ID (`MMS200_Basic.json` →
  `MMS200_Basic`) and key names are trimmed and uppercased.
- A declaration must name a parent and declare the same non-zero number of
  parent and child keys; a malformed declaration fails contract loading.
- The declarations participate in `contract_hash`, so a template change also
  makes stored validation and migration checks stale.
- The six curated templates already declare:

  | Child | Parent | Keys |
  |---|---|---|
  | `MMS200_Fac` | `MMS200_Basic` | `ITNO` → `ITNO` |
  | `MMS200_Whs` | `MMS200_Fac` | `FACI + ITNO` → `FACI + ITNO` |
  | `PDS001_Header` | `MMS200_Basic` | `ITNO` → `PRNO` |

  Keys match by position, so `PDS001.PRNO` is checked against
  `MMS200_Basic.ITNO` without a separate mapping rule.

### Migration set

- `MigrationSet` is the project's target runs in declared load order, one run per
  target. Adding a target adds a member; relinking a source updates that member;
  removal is explicit.
- `TargetRun` keeps the project-owned source, division, and status. Plan, mapping,
  validation, and contract state stay with their owners and enter the set as
  fingerprints, so the manifest does not duplicate derived state.
- Each member reports `empty`, `unvalidated`, `stale`, `blocked`, or `ready`,
  plus rows, error/warning counts, division, validation timestamp, and declared
  dependencies.
- `migration_set_get` rebuilds the live member view and compares the stored
  fingerprint with the current one. A source hash or on-disk source state, plan
  version, mapping version, contract hash, validation timestamp, division, or
  project-company change makes the stored results **Inputs changed** (stale).
  A source that changed or went missing also keeps dependent checks `pending`
  with relink guidance, even before the next relink.
- `project_remove_target` removes the run and its plan, mapping, validation
  folder, and cached migration-set results.

### Cross-check execution

- `migration_set_check` runs only when both sides are validated and neither is
  stale or blocking. Otherwise the report is `pending` with the blocking reason,
  or `missing-parent` when the parent target is not in the project.
- The check reads `validation/<run>/clean.parquet` for both sides; it never reads
  M3 and never writes business data.
- Keys are trimmed and uppercased before comparison, matching the legacy
  migration set; the issue keeps the raw values for the audit trail.
- A child key that has no parent row is an `orphan` error tied to `src_row`.
- A blank child key is a `missing_key` warning tied to `src_row`; a blank parent
  key is an aggregated `missing_key` warning.
- A declared key column missing from either validated output is a
  `missing_key` warning and stops the row comparison.
- Results are `passed`, `warned`, `failed`, `pending`, or `missing-parent`.
  Issues use the shared validation record shape with stage `cross-check`.
- Up to 2,000 issues are stored per report; counts remain complete and
  `issues_truncated` marks the cap.
- Results and member fingerprints are written atomically to
  `<project>/migration/set.json`.

### UI

- The project page now has a **Migration set** canvas: ordered target cards,
  dependency arrows, validation health, division, source state
  (Linked/Changed/Missing/Unreadable), declared parent chips, and per-dependency
  result chips.
- A failed check is visible without opening logs. The cross-check list shows the
  child → parent route, key pair, counts, message, and the first three issues
  with source rows.
- **Run cross-checks** runs the set and updates the canvas; stale results stay
  visible but are marked and dimmed until re-run.
- **Open pipeline** opens mapping and validation for a linked target (or the
  source panel when no source is linked).
- **Remove** uses an inline confirmation and warns that the plan, mapping, and
  validation are removed with the target.
- The approval gate is shown as a Slice 8 placeholder; cross-check failures are
  set-level findings and do not overwrite the validation-owned run status.

## Verification

### Automated

- `cargo test --manifest-path src-tauri/Cargo.toml`: **74 passed**.
  - New tests cover cross-check parsing, normalized parent IDs, matching keys,
    case-insensitive/trimmed key comparison, per-row orphan `src_row`, different
    key names (`ITNO` → `PRNO`), composite keys, missing key columns, blank child
    and parent keys, the issue cap, missing-parent, pending and changed-source
    planning, validated Parquet job execution, and explicit target removal.
- `python -m pytest`: **128 passed** (unchanged adapter/export suite).
- `npm.cmd run check`: **0 errors, 0 warnings**.
- `npm.cmd run build`: passes.
- `git diff --check`: clean.

### App flow

Exercised against a fresh project through the running Tauri app with:

| Target | Key fields | Validation |
|---|---|---|
| `MMS200_Basic` | `ITNO`, `ITDS`, `ITTY`, `UNMS` | 2 rows, 0 errors |
| `MMS200_Fac` | `FACI`, `ITNO` | 2 rows, 0 errors |
| `MMS200_Whs` | `FACI`, `WHLO`, `ITNO`, `RESP` | 2 rows, 0 errors |
| `PDS001_Header` | `FACI`, `PRNO` | 2 rows, 0 errors |

1. All four members showed **Validated** with the declared dependencies.
2. Basic → Facility and Facility → Warehouse passed.
3. PDS001 `PRNO=A999` produced one `orphan` error on `src_row` 1; the set showed
   **Failed**.
4. Replacing the PDS source and revalidating made `checks_stale` true in the
   backend and showed **Inputs changed** in the canvas.
5. Clicking **Run cross-checks** in the UI re-ran all three as passed and cleared
   the stale state.
6. Removing PDS001 through the inline confirmation removed the manifest entry,
   plan, mapping, validation folder, and `migration/set.json`; re-adding the
   target restored the four-member set.

### Installer

- Artifact: `src-tauri/target/release/bundle/nsis/M3 Migration Workbench_0.1.0_x64-setup.exe`
- Size: 68,744,702 bytes (65.56 MiB)
- SHA-256: `AA6F03EE44858341C36BDCBD8D4AF5AEE94FFC06CFF849E7786A1180EC05B61F`
- Bundled sidecar unchanged from Slice 4: 63,584,996 bytes (60.64 MiB).
- `scripts/smoke-installed.ps1` passed: silent install, installed sidecar
  ping/read/apply/export (`M3_READY_items.csv`, `ERRORS_items.xlsx`), installed
  app window ready, silent uninstall.
- Supersedes the Slice 4 installer (`66D0CAFF…EA1D9C8`).

## Limits

- Approval/generation and the actual gate over cross-check errors arrive in
  Slice 8. This slice reports failures; it does not generate or block an upload.
- Load order is the declared template order; there is no manual reorder in this
  slice.
- Cross-check issues are not yet written into the ERRORS workbook; that belongs
  with the Slice 8 evidence export.
- Checks are declared relationships only. There is no reconciliation, retry
  workbook, EVS100 trigger, or live metadata.
- Tenant/company isolation is structural in the project model; tenant-aware
  cache scoping and rebinding arrive in Slice 6. The fingerprint currently uses
  the template contract hash; the live metadata snapshot hash joins it in Slice 6.
- PDS001 component lines remain out of scope until the AddMatl contract is
  curated; the current PDS001 contract checks header rows only.
