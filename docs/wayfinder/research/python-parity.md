# Python migration behavior inventory (release-1 parity)

**Wayfinder ticket:** [#4 — Inventory Python migration behavior for release-1 parity](https://github.com/msbuk1/M3DataCleanser/issues/4)  
**Status:** Research note and recommendation, not a product-direction decision. The parity gate itself belongs to [#10](https://github.com/msbuk1/M3DataCleanser/issues/10); the end-to-end workflow belongs to [#7](https://github.com/msbuk1/M3DataCleanser/issues/7).  
**Python source inspected:** `msbuk1/M3DataCleanser` branch `main` at `5e1b15b` (2026-11-28). The Python application is not present on the prototype branch; it was read from `origin/main` without checking out or modifying `main`.  
**Tauri source inspected:** `prototype/tauri-vertical-slice` at `caccd54` (the checked-out worktree), plus `main` at `5e1b15b` where the ION API and metadata prototype supersedes the cloud browser-session spike.  
**Verification:** `python -m pytest -q` in the `main` tree: **104 passed in 4.34 s** (2026-11-28).

This note inventories what the Python application actually does, distinguishes that from what its README claims, and classifies the user-visible migration behavior for release-1 parity. Citations are to files and tests, not to implementation preferences.

---

## 1. Short version

The Python application is a **local M3 migration-preparation workbench**, not an uploader or a migration project system:

- It loads CSV or the first Excel sheet, profiles it, applies a reusable cleansing recipe, maps legacy columns to one of six M3 MI targets, validates against template field metadata and tenant code lists, and exports a ready CSV plus an ERRORS workbook.
- It can hold several validated targets in an in-memory migration set, re-check parent/child relationships from template declarations, and export one CSV per target plus a combined ERRORS workbook.
- It never connects to M3, has no M3 credentials, no MI metadata client, no EVS100 handoff, no load status, and no persistent project or migration set. Those are release-1 additions, not Python parity.
- The durable parity core is: **six-target catalogue + eight recipe operations + mapping + template/code validation + cross-target orphan checks + deterministic exports + source-row traceability + issue audit shape**.
- The current Tauri slice is not a parity reference. It loads CSV only, renumbers `src_row`, and validates hard-coded sample fields rather than the target catalogue. `main` adds ION API and metadata discovery, but not the migration workflow.
- Several apparent Python behaviors are **not implemented** or are unreachable in the shipped templates: CUNO autonumber/YREF mapping, duplicate-key and key-space checks on the six real templates, and meaningful whitespace profiling after load. These must be decided, not copied.
- The Python `ERRORS` workbook does **not** retain recipe changes or dedupe row detail through validation: `Session.apply_recipe()` returns notes but does not store them, and `validate()` replaces the issue set. A release-1 audit requirement is therefore a fix/new behavior, not parity.

---

## 2. How to read the classifications

| Classification | Meaning in this note |
|---|---|
| **Must preserve** | A user-visible migration outcome or audit contract. If it changes, a consultant can make a different migration decision or lose traceability. |
| **Can simplify** | The outcome matters but the current UI, storage location, file shape, or implementation can be reduced or replaced without changing the migration result. |
| **Should drop from release-1 parity** | Not needed for migration correctness, not actually implemented, unsafe, or already superseded. Some items may return later as separate features. |
| **Defect / decision needed** | Current behavior is contradictory, dead, or ambiguous. Do not encode it as parity until #10 or the relevant ticket decides. |

---

## 3. End-to-end user workflow

The application window is a four-step flow titled `Profile -> Cleanse -> Map -> Validate/Export` (`app/ui/main_window.py:1`), with additional Migration and per-target details. The README describes the shorter user story: “Open CSV/Excel → pick template → Validate → Export”; for multi-file loads, “Validate then **Add to migration** for each target, then **Check migration** and **Export migration**” (`README.md:16`).

### 3.1 Source load

**What happens**

- **Open** accepts `*.csv *.xlsx *.xls` (`app/ui/main_window.py:307-311`). A recent-files menu lists saved paths (`app/ui/main_window.py:279-305`).
- For CSV, the loader tries UTF-8-with-BOM, CP1252, then Latin-1, and comma, semicolon, tab, then pipe delimiters. It accepts the first candidate with more than one column; otherwise it retries a single UTF-8 BOM read (`app/core/io.py:27-41`).
- For Excel, it reads only the **first sheet** (`app/core/io.py:42-44`).
- All values are read as strings with `keep_default_na=False`, preserving leading zeros; header names are trimmed, uppercased, and de-duplicated with `__1`, `__2` suffixes, and blank headers become `UNNAMED` (`app/core/io.py:10-21`, `app/core/io.py:24-45`).
- Entirely empty columns and rows are dropped; every remaining value is trimmed (`app/core/io.py:46-50`).
- The frame index is renamed `src_row`; it is the original 0-based **data-row** position. Dropping an empty row leaves a gap rather than renumbering (`app/core/io.py:5-7`, `app/core/io.py:51`; `tests/test_io.py:20-28`).
- After load, the UI shows a 500-row raw preview and a profile table, pushes the file onto recent files, computes a raw cleanliness score, renders auto-mapping, and switches to the mapping tab (`app/ui/main_window.py:313-330`).

**Evidence:** `app/core/io.py:24-52`; `tests/test_io.py:10-44` (CP1252 semicolon file, preserved leading zeros, empty-row gap, duplicate headers, `_unique`); `tests/test_session.py:46-52` (load auto-maps and profiles).

**Parity notes**

- **Must preserve:** CSV and Excel input, text-preserving load, header normalization, first-sheet behavior until a sheet picker exists, and a stable 0-based source-row identity that survives cleansing and dedupe. If a release-1 error says “row 12”, it must refer to the same source row a Python ERRORS sheet would.
- **Must preserve:** source files are read-only; no code path writes the source file (`BUILD_PLAN.md:559`; export writes new names in `app/core/session.py:177-194`).
- **Can simplify:** the exact encoding/delimiter candidate order can change if the same realistic files load. The user-visible contract is “legacy CSV variants load with text intact”.
- **Decision needed:** the loader trims every value before the user sees it. This makes the profile’s `whitespace_issues` metric always zero and makes a `trim` recipe a no-op on loaded CSV/Excel data unless inner spaces are collapsed. See §8.4 and the profile row in §7.2.

### 3.2 Target selection and target catalogue

**What happens**

- The toolbar combo is populated from `TARGETS.list()`, which is the six templates in declared `order`, then name (`app/ui/main_window.py:79-81`; `app/core/targets.py:101-103`). The first entry is therefore `MMS200_Basic.json` (order 1).
- Changing the combo calls `Session.set_target()`, which invalidates validation only when the target name changes, then auto-maps (`app/ui/main_window.py:332-334`; `app/core/session.py:63-66`).
- `Session.auto_map()` suggests mappings against the selected target and drops any previous mapped field the new target does not have (`app/core/session.py:68-79`). The test asserts target switching invalidates and that all retained values belong to the new target (`tests/test_session.py:129-137`).
- Targets are composed once from `templates/*.json` and `templates/code_tables.json`; `Targets.reload()` exists but no UI calls it (`app/core/targets.py:64-95`; no `reload` call in `app/ui/main_window.py`). Editing tenant codes while the app runs therefore requires a restart.
- There is no custom target, no target version, no per-project target selection, and no persistence of the selected target. The six targets are the release-1 curated set from issue #1.

**Evidence:** `app/core/targets.py:22-61`, `app/core/targets.py:81-110`; `tests/test_targets.py:40-98`; `templates/*.json`.

**Parity notes**

- **Must preserve:** the six target identities, their field metadata, load order, and the rule that MMS200 defaults stay scoped to MMS200 targets. CRS/PDS targets get no MMS defaults; a supplier `ORTY` must come from the source (`tests/test_targets.py:80-93`; `tests/test_validate.py:175-180`).
- **Can simplify:** the filename including `.json` is the target’s displayed name and audit marker (`target.name`, e.g. `MMS200_Basic.json`). Keep a stable ID internally, but a friendlier label can be shown in release 1 as long as exported `target` values remain comparable.
- **Should drop from release-1 parity:** “edit `code_tables.json` and restart” as a user workflow. Tenant code configuration needs a supported path (file plus explicit reload, or settings UI); the mechanism is not a parity requirement.
- **Defect / decision:** `Target.keys`, `mi_program`, and `transaction` are loaded but unused by the Python app. `Target.from_template()` also ignores `autonumber` and `legacy_map`. They are metadata for a future MI/metadata integration, not current behavior (§8.2, §8.3).

### 3.3 Cleanse recipe

**What happens**

- The recipe is an ordered list of enabled/disabled step objects. The UI can add, edit, delete, move up/down, undo the last step, apply, save, and load (`app/ui/main_window.py:138-183`, `app/ui/main_window.py:336-398`).
- Eight operations are registered: `trim`, `change_case`, `find_replace`, `normalize_number`, `normalize_date`, `map_codes`, `fill_defaults`, `drop_duplicates` (`app/core/transforms.py:161-174`). The step dialog exposes per-operation parameters and defaults `whole_cell` to true for `find_replace` (`app/ui/step_dialog.py:7-16`, `app/ui/step_dialog.py:74-143`, `app/ui/step_dialog.py:145-188`).
- Each changed cell becomes a `changed` note with source row, before and after values. Dedupe emits one table-level `deduped` note with before/after row counts and no row (`app/core/transforms.py:14-27`, `app/core/transforms.py:146-158`; `tests/test_source_row.py:48-85`).
- Bad steps do not crash: unknown ops, missing columns, and bad parameters become `skipped` warnings (`app/core/transforms.py:177-211`; `tests/test_source_row.py:88-112`). Disabled steps are skipped (`app/core/transforms.py:180-182`), but the UI has no enabled toggle; only loaded JSON can create one.
- Recipe JSON is `{version: 1, steps: [...]}`; loading normalizes missing `id` to `s01…` and missing `enabled` to true (`app/core/session.py:145-159`; `tests/test_session.py:157-168`).
- Applying a recipe stores only the cleaned frame and returns notes; it does not store the notes on the session (`app/core/session.py:115-120`). The UI displays only a note count and score, then validation replaces the issue set (`app/ui/main_window.py:504-526`; `app/core/session.py:123-133`).
- The loader already trims every cell, so `trim` on loaded data is normally a no-op; “collapse inner spaces” still has an effect (`app/core/io.py:49-50`; `app/core/transforms.py:30-40`).

**Evidence:** `app/core/transforms.py:30-211`; `app/ui/step_dialog.py:7-188`; `tests/test_source_row.py:21-124`; `tests/test_session.py:55-126`.

**Parity notes**

- **Must preserve:** all eight operations and their user-visible effects; skip-instead-of-crash; per-cell `changed` records with before/after and source row; recipe round-trip; apply-invalidates-validation.
- **Must preserve or explicitly repair:** the audit trail from recipe changes. Today the notes vanish before export (§8.5). If release 1 claims “ERRORS contains changes”, that is new behavior.
- **Can simplify:** step IDs, enabled flags, dropdown metadata, and the two-pane editor are UI details. `drop_duplicates` only exposes whole-row or one-column subset in the dialog (`app/ui/step_dialog.py:137-143`, `app/ui/step_dialog.py:178-188`); multi-column subsets exist only in JSON.
- **Should drop from release-1 parity:** AI recipe suggestions (the “AI suggest” button) are optional and network-dependent; they are not needed to produce a correct migration file (§3.8).

### 3.4 Mapping

**What happens**

- Auto-mapping normalizes legacy headers by removing non-alphanumerics and uppercasing, then tries an exact M3 field-name match, a small alias table (`ITEM -> ITNO`, `DESC -> ITDS`, `CUSTOMER -> CUNO`, `COUNTRY -> CSCD`, etc.), and finally a substring match in either direction (`app/core/mapping.py:7-40`).
- Mapping is always editable in a table of legacy column, M3 field, description, length, required flag, and type (`app/ui/main_window.py:128-132`, `app/ui/main_window.py:561-589`). The header shows source-column count, mapped count, and missing required fields (`app/ui/main_window.py:590-601`).
- `apply_mapping()` keeps only mapped columns, renames them to uppercase M3 names, and drops everything else (`app/core/mapping.py:43-51`). Validation raises “map at least one column to an M3 field” only when the mapped frame has no columns (`app/core/session.py:123-133`; `tests/test_session.py:148-154`).
- Mapping round-trips as JSON; loading merges only keys present in the current source frame (`app/core/session.py:161-174`; `tests/test_session.py:171-179`).
- Auto-map is a convenience, not authoritative. On the CRS610 fixture headers `CUSTNO, NAME, STREET, COUNTRY, TYPE`, it maps `CUSTNO -> CUNO` and `COUNTRY -> CSCD`, but leaves `NAME`, `STREET`, and `TYPE` blank; the customer target then reports missing `CUTM`, `CUNM`, and `CUA1`. The session helper in `tests/test_session.py:11-17` supplies those mappings manually.
- A source column can be mapped to any field in the dropdown, including one already chosen by another source column. `apply_mapping()` does not prevent duplicate target names; two source columns mapped to `CUNO` produce two uppercase `CUNO` columns, which downstream checks are not written to handle.

**Evidence:** `app/core/mapping.py:21-59`; `app/ui/main_window.py:561-638`; `tests/test_session.py:46-52`, `tests/test_session.py:129-137`, `tests/test_session.py:148-154`, `tests/test_session.py:171-179`.

**Parity notes**

- **Must preserve:** manual mapping, only-mapped-columns export, uppercase M3 field names, mapping save/load, and required-field visibility. Auto-suggest may improve or change; it is not the contract.
- **Must preserve:** changing the mapping invalidates validation; identical mapping does not (`app/core/session.py:81-85`; `tests/test_session.py:85-106`).
- **Decision needed:** reject duplicate target-field mappings, or define last-one-wins. The current output can contain duplicate column labels and ambiguous validation.
- **Can simplify:** the heuristic alias table and substring fallback; a better suggester is fine as long as the user can always override and see required gaps.

### 3.5 Validation

**What happens**

- `prepare()` applies target defaults to empty cells **only when the column exists**, then for `Customer` mirrors the first 10 characters of `YREF` into an empty `ALCU` (`app/core/validate.py:16-32`).
- `check()` is read-only and reports:
  - `missing_column` for a required field absent from the frame, at column level (row `None`);
  - `mandatory_blank` for blank required cells, except `CUNO` on a `Customer` target;
  - `too_long` when a value exceeds the template length;
  - `bad_format` for spaces and `duplicate_key` for duplicated nonblank values **only when the field spec has `rule == "upper_nospace_unique"`**;
  - `bad_code` for values outside a template-declared code table, with an optional canonical meaning in the message;
  - `bad_format` for invalid `EMAIL` values, excluding placeholders (`app/core/validate.py:35-125`).
- Severity is assigned once by kind: all errors except `skipped` (warn) and `changed`/`deduped` (note) (`app/core/issues.py:41-52`). The issue also carries stage, target, row, field, before/after, and message.
- The customer `CUNO` exemption is effectively unused today because `CUNO` is not `required` in `CRS610.json`; the exemption would matter only if the template marked it required (`templates/CRS610.json:5-8`; `app/core/validate.py:49-53`).
- Validation does not block export or adding to the migration set. `Session.export()` and `Session.add_to_migration()` require only that `validated` is true, not that the error count is zero (`app/core/session.py:135-142`, `app/core/session.py:177-179`, `app/core/session.py:196-201`; `tests/test_session.py:139-145`).

**Critical fact: duplicate-key and key-space checks are dead for the six shipped templates.** No file in `templates/` contains a `rule` key; the only target with `upper_nospace_unique` is the synthetic test target in `tests/test_validate.py:8-12`. Therefore, for real `MMS200_Basic.json`, duplicate `ITNO` values do not produce `duplicate_key` today, and the sample’s duplicate `A002` is only caught by the Tauri prototype’s hard-coded validator (`src-tauri/src/inspection.rs:105-113`), not by the Python application. The same applies to spaces in keys. This is a defect or an unfinished rule, not a behavior to preserve as-is.

**Evidence:** `app/core/validate.py:16-125`; `app/core/targets.py:40-61`; `templates/*.json` (no `"rule"` anywhere); `tests/test_validate.py:46-180`; `tests/test_issues.py:8-92`.

**Parity notes**

- **Must preserve:** required-column, mandatory-blank, length, declared-code, email, source-row, field, target, stage, and severity semantics; `prepare` before `check`; check does not mutate its input (`tests/test_validate.py:166-172`); all changes invalidate validation.
- **Must preserve:** template-scoped code tables only. A target with no declared code tables gets no code errors (`tests/test_validate.py:104-110`).
- **Must preserve:** empty code cells are allowed (`tests/test_validate.py:98-101`), and placeholder emails are not validated (`tests/test_validate.py:120-123`).
- **Must preserve:** the message names the canonical meaning when known (`USA means US`; `FRANCE means FR; FR not in code_tables`) (`tests/test_validate.py:83-95`; `tests/test_session.py:67-78`).
- **Must preserve:** defaults are target-scoped, not global. `MMS200_Basic` defaults `STAT=20`, `RESP=MIG`, `MABU=1`, `PRVG=01`; `MMS200_Whs` defaults `STAT=20`, `ALMT=1`, `STMT=1`, `SPMT=1`, `STRL=1`, `PLCD=01`, `ABCD=A`, `ABFC=A`, `ACOC=A`, `PUIT=1`, `ORTY=P01`, `CPCD=001` (`templates/code_tables.json:52-71`; `tests/test_targets.py:80-82`, `tests/test_validate.py:126-137`).
- **Defect / decision:** defaults do not add missing columns. A required field with a target default still raises `missing_column` if the source omits the column (`app/core/validate.py:21-24`, `app/core/validate.py:41-46`). Decide whether release 1 should materialize default columns.
- **Defect / decision:** duplicate-key and key-space checks must be enabled deliberately. The Tauri prototype currently flags duplicates unconditionally, which would be a behavior change from Python if left as-is.
- **Defect / decision:** validation is permissive: a migration can be exported with error-severity issues. Decide whether release 1 requires an explicit acknowledgment or blocks export. Do not assume Python blocks errors.

### 3.6 Migration set and cross-target checks

**What happens**

- `Session.add_to_migration()` requires a validated current frame, then calls `MigrationSet.add(target, clean)`. The set is keyed by target name, so adding the same target replaces its member (`app/core/session.py:196-201`; `app/core/migration.py:34-37`; `tests/test_migration.py:38-46`).
- The UI can check, export, remove the selected member, and clear the set (`app/ui/main_window.py:224-250`, `app/ui/main_window.py:668-743`). The member table shows order, target, row count, and error/warn/note counts.
- Load order is target `order`, not insertion order: Basic, Fac, Whs, CRS610, CRS620, PDS001 (`app/core/migration.py:53-57`; `tests/test_migration.py:49-54`).
- `check()` re-runs every member’s per-target checks, then every cross-check declared by each target. It caches nothing, so the frames are the truth (`app/core/migration.py:59-65`).
- Cross-check declarations:
  - `MMS200_Fac.json` parent `MMS200_Basic.json` on `ITNO`.
  - `MMS200_Whs.json` parent `MMS200_Fac.json` on `FACI+ITNO`.
  - `PDS001_Header.json` parent `MMS200_Basic.json` on `ITNO -> PRNO`.
  - CRS610 and CRS620 declare no cross-checks (`templates/MMS200_Fac.json:16-25`, `templates/MMS200_Whs.json:19-29`, `templates/PDS001_Header.json:17-26`; `tests/test_migration.py:199-206`).
- If a parent is absent, each child cross-check emits a `skipped` warn: “parent X not in migration set”. If a key column is missing or undeclared, it emits a `skipped` warn with the missing columns. Orphans are `orphan` errors with child target, source row, and a `FACI|ITNO` style before value (`app/core/migration.py:67-113`; `tests/test_migration.py:57-142`).
- Composite keys are uppercased, trimmed, joined with `|`, and compared as a pair; the test expects only the orphan `200|B` (`app/core/migration.py:20-24`, `app/core/migration.py:100-112`; `tests/test_migration.py:83-111`).
- Opening a different source file resets current-file state but preserves the migration set (`tests/test_session.py:181-189`).

**Evidence:** `app/core/migration.py:27-136`; `app/core/session.py:196-201`; `app/ui/main_window.py:668-743`; `tests/test_migration.py:38-206`.

**Parity notes**

- **Must preserve:** add/replace by target, explicit remove/clear, load order from templates, per-target checks plus declared cross-checks, missing-parent warn, missing-key warn, orphan error with source row and composite key, and migration surviving a new file load.
- **Must preserve:** migration export writes one CSV per member and one combined ERRORS workbook (`app/core/migration.py:115-127`; `tests/test_migration.py:165-183`).
- **Defect / decision:** migration members are snapshots. Editing the open file after “Add to migration” does not update the member; the user must add it again. The UI has no stale-member indicator. For release 1, decide whether to auto-refresh, prompt, or mark stale.
- **Defect / decision:** `MigrationSet` stores only target and frame, not source path, source row count, recipe, mapping, or timestamp (`app/core/migration.py:27-37`). `M3_READY_MMS200_Basic.csv` cannot be traced back to a source file from the set or the combined ERRORS sheet. This is a release-1 audit gap, not Python parity.
- **Not present:** no persisted migration set, no project name, no resume, no versioning. Those are new release-1 capabilities (#7, #9, #11).

### 3.7 Export and ERRORS audit

**What happens**

- Current-target export writes four files next to the source (or to a chosen directory when called directly):
  - `M3_READY_<source-stem>.csv`
  - `ERRORS_<source-stem>.xlsx`
  - `MAP_<source-stem>.json`
  - `RECIPE_<source-stem>.json`
  (`app/core/session.py:177-194`; `tests/test_session.py:55-79`).
- Migration export writes `M3_READY_<target-stem>.csv` per member plus `ERRORS_MIGRATION.xlsx`; it does not write per-member MAP/RECIPE files (`app/core/migration.py:115-127`; `tests/test_migration.py:165-183`).
- CSV export uses `index=False`, so `src_row` is never written. The test asserts this for migration CSV (`tests/test_migration.py:175-177`); the same `index=False` is used for current-target CSV and the ERRORS sheet (`app/core/session.py:184-189`).
- ERRORS legacy columns are `row, field, issue, value, stage, severity, target` (`app/core/issues.py:54`, `app/core/issues.py:100-110`). README line 33 lists six columns and omits `target`; the code and `tests/test_issues.py:44-47` confirm seven.
- `row` is blank for column-level issues and dedupe notes; otherwise it is the 0-based source data row. `value` prefers `before`, falling back to `after` or empty (`app/core/issues.py:80-85`; `tests/test_issues.py:31-34`, `tests/test_issues.py:50-51`).
- The sheet has no formatting, autofilter, frozen header, or human-readable title; it is a plain `to_excel` of the legacy frame (`app/core/session.py:188-190`; `app/core/migration.py:124-126`). Empty issue sets still write the headers because `Issues.frame()` supplies columns (`app/core/issues.py:180-183`; `tests/test_issues.py:82-92`).
- **Recipe notes are lost before export.** `apply_recipe()` returns notes and invalidates validation; `validate()` then sets `issues` to check results only; `export()` writes `self.issues`. The UI shows the note count in the status bar, then validation replaces the issue table. A working probe with a `change_case` step produced one `changed` note and an ERRORS workbook with zero rows. Dedupe notes and skipped recipe steps behave the same way.
- **Dedupe row identity is lost for dropped rows.** `op_drop_duplicates()` emits only counts (`before`/`after`) and no row; kept rows keep their source labels, but there is no record of which source rows were removed (`app/core/transforms.py:146-158`; `tests/test_source_row.py:79-85`).
- **Changed values show the old value in ERRORS.** `Issue.value` prefers `before`; `after` is not in the legacy projection. The full issue frame has `after`, but export uses `legacy=True` (`app/core/issues.py:80-110`; `app/core/session.py:188-189`).

**Evidence:** `app/core/session.py:177-194`; `app/core/migration.py:115-127`; `app/core/issues.py:54-110`; `tests/test_session.py:55-79`; `tests/test_migration.py:165-183`; `tests/test_issues.py:31-51`, `tests/test_issues.py:82-92`.

**Parity notes**

- **Must preserve:** file names, CSV/Excel formats, one CSV per migration target, combined migration ERRORS, stable legacy columns, source row identity, and no `src_row` in user-facing CSV.
- **Must preserve or explicitly replace:** `target` in ERRORS. It is essential for multi-target audit even though the README omits it.
- **Must preserve or repair:** audit of recipe changes and dropped rows. The current app does not provide it. For release 1, retain the full issue record (before/after, stage `recipe`, row) and project it to ERRORS, or add a separate audit sheet/log.
- **Can simplify:** MAP/RECIPE sidecar files can be optional or consolidated into a project artifact; they are not required for the load CSV. The four-file current-target bundle is convenient but not a migration-correctness contract.
- **Can simplify:** plain Excel formatting. Freeze panes and filters are usability, not parity.
- **Decision needed:** export with errors. The current app permits it. If release 1 blocks, that is a deliberate behavior change and needs user-facing language, not a silent regression.

### 3.8 Settings, credentials, and AI

**What happens**

- Settings are file-backed at the repository root: `.settings.json` (`app/core/settings.py:28-30`). Defaults are `M3_AI_BASE_URL=https://token-plan-ams.xiaomimimo.com/v1`, `M3_AI_MODEL=mimo-v2.6-pro`, empty key, `theme=system`, empty recent list (`app/core/settings.py:17-23`).
- Reads prefer a truthy environment variable, then a non-empty file value, then defaults (`app/core/settings.py:49-56`). Updates write only the file, never the environment, and an empty AI key never erases a saved key (`app/core/settings.py:58-69`; `tests/test_settings.py:44-61`).
- Recent files are newest-first, at most 10, existing paths only; stale entries are hidden but not pruned from the file (`app/core/settings.py:25`, `app/core/settings.py:71-82`; `tests/test_settings.py:91-125`).
- The settings dialog edits AI key, base URL, model, and theme; “Test AI” uses the values as typed without saving (`app/ui/settings_dialog.py:11-82`; `app/core/ai_assist.py:80-82`). Theme is applied at startup and after save (`app/main.py:7-15`; `app/ui/main_window.py:399-406`).
- AI mapping sends headers plus up to three samples from the first 20 columns; AI recipe suggestions send profile rows, samples, and top values, with request bodies truncated to 4000/6000 characters (`app/core/ai_assist.py:85-131`). AI map falls back to the heuristic when not configured; AI recipe reports an error step when the call fails (`app/ui/main_window.py:435-502`).
- The Python app has **no M3 credentials**, no tenant URL, no `.ionapi`, no token, and no M3 network code. The AI key is the only credential-like setting. It is stored in plain text in `.settings.json`, which is gitignored (`README.md:37`; `.gitignore:1-3`; `app/core/settings.py:7-8`).
- The newer Tauri `main` prototype has a separate ION API Authorized App flow. It stores only the selected `.ionapi` path in app config, keeps the client secret in the file, holds the bearer token in memory, and reuses a dedicated SSO profile. This is release-1 authentication work, not Python parity (`src-tauri/src/ionapi_prototype.rs:2`, `src-tauri/src/ionapi_prototype.rs:155-166`, `src-tauri/src/ionapi_prototype.rs:200-215`; `docs/ionapi-connection-results.md:8-55`).

**Evidence:** `app/core/settings.py:17-86`; `app/core/ai_assist.py:18-131`; `app/ui/settings_dialog.py:11-82`; `tests/test_settings.py:20-125`; `README.md:37`.

**Parity notes**

- **Must preserve:** settings survive restart; recent files work. If AI is retained, a saved AI key is visible next launch and testing AI does not mutate settings (`tests/test_settings.py:64-85`; `BUILD_PLAN.md:431-444`).
- **Can simplify:** move settings to app data, drop environment overrides for end users, and drop the theme control. Those are implementation and preference, not migration correctness.
- **Should drop from release-1 parity:** plaintext AI key storage, vendor-specific default endpoint/model, theme switching, and the AI mapping/recipe buttons as gate items. AI may return as an optional feature with a secure key store; it should not be a parity blocker.
- **New, not parity:** ION API authentication, tenant context, credential storage, and offline token/profile behavior. Issue #1 assigns these to release 1; they have no Python equivalent.

### 3.9 Files and persistence

**What happens**

- `.settings.json` and `*.ionapi` are gitignored; generated `M3_READY_*.csv`, `ERRORS_*.xlsx`, `MAP_*.json`, and `RECIPE_*.json` are also gitignored (`.gitignore:1-3`, `.gitignore:11-15`).
- The only durable state is `.settings.json` (AI/theme/recent) and whatever the user explicitly saves as recipe/mapping/export files. There is no project file, no migration-set file, no run log, and no database.
- Recipe and mapping dialogs default to a relative `recipes/` directory (`app/ui/main_window.py:528-544`, `app/ui/main_window.py:624-638`). There is no guarantee the directory exists; Qt prompts for a path.
- Exports overwrite fixed names in the chosen directory. There is no timestamp, version, backup, or atomic write (`app/core/session.py:184-193`; `app/core/migration.py:120-126`).
- The migration set lives only in the `Session` object and is lost when the app closes (`app/core/session.py:31-42`; `app/core/migration.py:27-37`).
- No source file is modified. No export includes the source path or a run identifier. Current-target `MAP`/`RECIPE` names encode the source stem; migration CSV names encode only the target.

**Parity notes**

- **Must preserve:** local-only operation, no source mutation, explicit export destinations, readable CSV/Excel artifacts.
- **Can simplify:** storage location and sidecar files. A single project artifact is likely clearer than loose per-file JSON, but that is a #7/#10 decision.
- **Should drop from release-1 parity:** repository-root `.settings.json` and relative `recipes/` defaults as product behavior. They are development conveniences.
- **Not present:** project persistence, run audit, migration resume, naming/versioning, team handoff. These are explicitly unresolved in issue #1 (“Not yet specified”) and are not Python parity.

---

## 4. Template and code-table facts

### 4.1 The six targets

| Order | Target file | Entity | MI program / transaction | Keys | Required fields | Defaults | Declared code tables | Cross-check |
|---:|---|---|---|---|---|---|---|---|
| 1 | `MMS200_Basic.json` | ItemBasic | `MMS200MI` / `AddItmBasic` | CONO, ITNO | STAT, ITNO, ITDS, RESP, UNMS, ITTY, MABU, PRVG (8) | `defaults_MMS200_Basic` | UNMS | none |
| 2 | `MMS200_Fac.json` | ItemFacility | `MMS200MI` / `AddItmFac` | CONO, FACI, ITNO | FACI, ITNO (2) | none | FACI | parent Basic on ITNO |
| 3 | `MMS200_Whs.json` | ItemWarehouse | `MMS200MI` / `AddItmWhs` | CONO, FACI, WHLO, ITNO | WHLO, ITNO, ALMT, STMT, SPMT, RESP, PLCD, ABCD, ABFC, ACOC, PUIT, ORTY, FACI, STRL, STAT, CPCD (16) | `defaults_MMS200_Whs` | FACI, WHLO | parent Fac on FACI+ITNO |
| 4 | `CRS610.json` | Customer | `CRS610MI` / `Add` | CONO, CUNO | CUTM, CUNM, CUA1 (3) | none | CSCD | none |
| 5 | `CRS620.json` | Supplier | `CRS620MI` / `AddSupplier` | CONO, SUNO | SUNO, SUNM, SUTY, CSCD, DTFM, ORTY, DT4T, DTCD, CUCD, CRTP, ATPR (11) | none | CSCD, CUCD | none |
| 6 | `PDS001_Header.json` | ProductStructureHead | `PDS001MI` / `Add` | CONO, FACI, PRNO | FACI, PRNO (2) | none | FACI, UNMS | parent Basic on ITNO -> PRNO |

Sources: `templates/MMS200_Basic.json:2-12`, `templates/MMS200_Fac.json:2-25`, `templates/MMS200_Whs.json:2-29`, `templates/CRS610.json:2-19`, `templates/CRS620.json:2-13`, `templates/PDS001_Header.json:2-26`; composed by `app/core/targets.py:40-61`. Required lists are derived from each field’s `required` flag, not from a separate template list (`app/core/targets.py:56`).

### 4.2 Defaults

`defaults_MMS200_Basic` and `defaults_MMS200_Whs` are the only default sets (`templates/code_tables.json:52-71`). `Target.from_template()` looks up `data["defaults_key"]` in the same code-tables file (`app/core/targets.py:42`, `app/core/targets.py:57`). CRS610, CRS620, Fac, and PDS001 declare no defaults and therefore get `{}` (`tests/test_targets.py:84-89`).

`prepare()` applies each default only where the target column already exists and the cell is exactly empty (`app/core/validate.py:21-24`). The values are stringified, so `MABU=1` becomes `"1"`. Defaults do not create missing columns.

### 4.3 Code tables and aliases

- The tenant lists are `FACI=["100","110"]`, `WHLO=["101","102"]`, `UNMS=["PCS","KG","M","L","BOX"]`, `CSCD=["SE","GB","DE","US","NL"]`, `CUCD=["SEK","GBP","EUR","USD"]` (`templates/code_tables.json:4-8`).
- The scalar `CONO="001"` and `DIVI="001"` are in the same file but are **not used by the Python application**. `Target.from_template()` only turns list-valued entries into `code_columns`; scalar entries are skipped (`app/core/targets.py:44-47`; comment at line 46). No prepare, validate, or export code reads them. `tests/test_targets.py:16-20` includes `CONO` in a fixture but only asserts `target.keys` at line 51.
- `aliases` map canonical values to known spellings for country, currency, UoM, status, payment, and account (`templates/code_tables.json:9-51`; `app/core/codes.py:38-64`). Matching normalizes case and non-alphanumerics, while also retaining the raw uppercase form for symbols such as `$` and `€` (`app/core/codes.py:34-51`; `tests/test_codes.py:14-35`).
- Validation uses the **tenant list**, not the alias canonical value. The alias only improves the message (`app/core/validate.py:88-110`). This is why `FRANCE` maps to `FR` in the message even though `FR` is not in the tenant `CSCD` list (`tests/test_validate.py:91-95`).
- Code validation is case-sensitive: `isin(allowed)` compares stored values exactly (`app/core/validate.py:92`). A value with surrounding spaces is not stripped before this comparison; the loader trims source values, but a recipe can introduce spaces.
- Only these columns are validated as codes in the shipped templates: Basic `UNMS`; Fac `FACI`; Whs `FACI`, `WHLO`; CRS610 `CSCD`; CRS620 `CSCD`, `CUCD`; PDS001 `FACI`, `UNMS`. Status/payment/account aliases exist for scoring and `map_codes`, but no shipped template declares a status/payment/account code table.
- `COLUMN_DOMAIN` maps country, currency, UoM, status, payment, and account columns (`app/core/codes.py:17-31`). The recipe dialog only exposes country, currency, and UoM for `map_codes` (`app/ui/step_dialog.py:126-131`), even though the AI prompt and code support status/payment/account (`app/core/ai_assist.py:104-113`; `tests/test_codes.py:38-43`).

### 4.4 Metadata the Python app does not use

- `keys`, `mi_program`, `transaction`, and `source_doc` are loaded or present but never drive load, validation, or export. `keys` has one test assertion; `mi_program`/`transaction` have no consumer (`app/core/targets.py:26-33`, `app/core/targets.py:48-60`; `tests/test_targets.py:51`).
- `autonumber` and `legacy_map` are present in `CRS610.json` but ignored by `Target.from_template()` (`templates/CRS610.json:15-19`; `app/core/targets.py:48-61`).
- `field.type` is read but not validated. There is no numeric, date, or integer check; only required, length, code, email, and the synthetic `upper_nospace_unique` rule (`app/core/validate.py:35-125`).
- Template field order is preserved for the mapping dropdown, but output CSV column order follows the source columns that were mapped, not template order (`app/core/mapping.py:43-51`; `app/core/session.py:127-133`).

---

## 5. Test inventory and what it proves

`pytest.ini` sets `testpaths = tests`; the suite is 104 tests. `tests/conftest.py` only inserts the repository root on `sys.path`.

| Test file | Tests | What it locks |
|---|---:|---|
| `tests/test_codes.py` | 6 | Canonical aliases, symbol matching, unknown values unchanged, domain map, shared catalogue vocabulary |
| `tests/test_io.py` | 4 | CP1252 semicolon load, leading zeros, empty-row gaps, duplicate header de-duplication |
| `tests/test_issues.py` | 11 | Severity by kind, frozen records, legacy columns/row blank, collector counts, error cells, stable empty frames |
| `tests/test_migration.py` | 11 | Replace, load order, orphans, missing parent, composite keys, missing key skip, per-target checks, export files/columns, real template relationships |
| `tests/test_profile.py` | 2 | Placeholders as missing, shape/missing/unique counts |
| `tests/test_score.py` | 8 | Clean score, notes don’t lower, errors lower, cell dedupe, schema errors separate, email, alias inconsistency |
| `tests/test_session.py` | 11 | Load/auto-map/profile, end-to-end load-clean-map-validate-export-migrate, invalidation, recipe moves/undo, target switch, export gating, recipe/map round-trip, migration survives |
| `tests/test_settings.py` | 12 | Defaults, file/env precedence, blank key preservation, restart visibility, endpoint/model, recent files |
| `tests/test_source_row.py` | 10 | Index preservation, dedupe gaps, alignment after dedupe, changed notes, map_codes, skip behavior, registry completeness |
| `tests/test_targets.py` | 11 | Load order, field/default/code composition, required derivation, unknown target, reload, real ordering/scoping, shared codes, alias union |
| `tests/test_validate.py` | 18 | Missing/mandatory/length, spaces/duplicates, bad codes and meanings, empty codes, declared tables only, email, defaults scoping, ALCU, no mutation, CRS620 ORTY, target marker |

**What the suite does not cover**

- No Qt/UI tests: `app/ui/main_window.py`, `step_dialog.py`, and `settings_dialog.py` have no test imports.
- No Excel load test; `test_io.py` covers CSV only.
- No test that the six real templates produce `duplicate_key` or key-space issues; the only such test uses a synthetic target (`tests/test_validate.py:8-12`).
- No test that a recipe `changed`/`deduped` note survives validation or appears in ERRORS.
- No test for `CRS610` CUNO autonumber/YREF/ALCU as a complete load-to-export flow; only `prepare()` ALCU derivation is tested (`tests/test_validate.py:148-163`).
- No test for `CONO`/`DIVI` scalar config, multi-sheet Excel, duplicate target mappings, export overwrite, error-blocked export, migration persistence/provenance, or large-file behavior.
- No AI network test; only AI settings/endpoint composition (`tests/test_settings.py:75-89`).
- No Tauri parity/contract tests against Python.

This matters for the parity gate: 104 green Python tests are strong evidence for the core helpers and the session/migration contract, but they do not prove every user-visible UI behavior or the dead rule paths.

---

## 6. Tauri prototype inventory

The checked-out prototype at `caccd54` is the Phase 1 vertical slice. `main` at `5e1b15b` adds ION API and metadata discovery (replacing the browser-session spike), but the migration workflow is still absent. Neither is a parity implementation.

| Capability | Python app | Tauri prototype | Evidence |
|---|---|---|---|
| CSV load | Encodings, delimiters, text preservation, header normalization, empty-row gaps | CSV only; default pandas CSV parsing; no encoding/delimiter fallback | `python_adapter/adapter.py:30-40` vs. `app/core/io.py:27-51` |
| Excel load | First worksheet, all values as text | Rejected: “This vertical slice accepts CSV files only” | `python_adapter/adapter.py:34-35`; `app/core/io.py:42-44` |
| `src_row` | 0-based source index, gaps preserved, not exported | Explicit first column, renumbered `range(len(frame))` after empty-row drop | `python_adapter/adapter.py:42-44`; `tests/test_io.py:20-28`; `tests/test_source_row.py:28-45` |
| Target catalogue | Six templates, order, required, defaults, code tables, cross-checks | None; validator hard-codes ITNO/DESC/FACI | `app/core/targets.py:64-110`; `src-tauri/src/inspection.rs:52-140` |
| Validation | Template-driven rules by target | Hard-coded ITNO len 10, DESC len 40, FACI 100/110, duplicate ITNO | `src-tauri/src/inspection.rs:60-137` vs. `app/core/validate.py:35-125`; note real `ITDS` length is 60 and `ITNO` is 15 |
| Recipe | Eight ops, UI, notes, save/load | None | `app/core/transforms.py:161-211`; `src/routes/+page.svelte:137-286` |
| Mapping | Auto + manual + save/load | None | `app/ui/main_window.py:561-638`; `src/routes/+page.svelte:137-286` |
| Migration set | Add/check/export/remove/clear | None | `app/core/migration.py:27-136`; `src/routes/+page.svelte:137-286` |
| Export | M3_READY/ERRORS/MAP/RECIPE and migration bundle | None | `app/core/session.py:177-194`; `app/core/migration.py:115-127` |
| Settings/AI/recent | File settings, AI map/recipe, recent files | None | `app/core/settings.py:17-86`; `src/routes/+page.svelte` has no settings panel |
| ION API auth | None | Dev-only prototype on `main`; release build only exposes inspect commands | `src-tauri/src/lib.rs:82-94` on `main`; `src/routes/+page.svelte:148-230`; `docs/ionapi-connection-results.md:8-55` |
| MI metadata | None | Dev-only transaction/table metadata catalogs on `main`; no validation use yet | `src-tauri/src/lib.rs:82-94`; `src/routes/+page.svelte:255-357`; `README.md:93-107` |
| Packaging | Not packaged (run from source) | NSIS per-user installer, bundled sidecar, sample smoke test | `docs/phase1-results.md:8-98`; `src-tauri/tauri.conf.json:26-45` |

The prototype’s UI exposes only preview and issues tabs (`src/routes/+page.svelte:214-285`), plus the development-only connection/metadata panels. The command surface is `inspect_csv` and `inspect_sample` (`src-tauri/src/lib.rs:42-73`); on `main`, the release build still registers only those two commands (`src-tauri/src/lib.rs:93-94`). The prototype is a packaging and seam proof, not a migration workbench.

The current-branch cloud browser-session prototype is explicitly experimental and hidden from release builds (`src-tauri/src/m3_prototype.rs:1-5`, `src-tauri/src/m3_prototype.rs:160-367`). `main` login `8f8d201` removed that fallback in favor of ION API (`docs/ionapi-connection-results.md:1-15`). It should not be part of release-1 parity.

---

## 7. Parity matrix

### 7.1 Must preserve for the release-1 gate

| # | User-visible behavior | Evidence | Why it is a gate |
|---:|---|---|---|
| M1 | Open CSV and Excel, preserve text and leading zeros, handle legacy encodings/delimiters, normalize headers, drop empty rows/columns, trim values | `app/core/io.py:24-52`; `tests/test_io.py:10-44` | Any change can corrupt keys or hide source rows before migration |
| M2 | Stable 0-based source-row identity that survives recipe, mapping, dedupe, validation, and migration; never exported as a data column | `app/core/io.py:5-7`, `app/core/io.py:51`; `tests/test_source_row.py:21-45`; `tests/test_io.py:20-28`; `tests/test_migration.py:175-177` | ERRORS must point to the same source row after dedupe; audit depends on it |
| M3 | Six-target catalogue with exact field names, lengths, required flags, order, and MI identity | `app/core/targets.py:40-61`, `app/core/targets.py:101-103`; `templates/*.json`; `tests/test_targets.py:74-98` | The curated target set is the release-1 scope; wrong metadata means wrong validation |
| M4 | Target-specific defaults, scoped to MMS200 Basic/Whs only; CRS/PDS get none | `templates/code_tables.json:52-71`; `app/core/validate.py:21-24`; `tests/test_targets.py:80-89`; `tests/test_validate.py:126-137`, `tests/test_validate.py:175-180` | Defaults determine whether common fields are blank; cross-target leakage changes files |
| M5 | Tenant code lists per target plus shared alias vocabulary; code errors name the canonical meaning | `templates/code_tables.json:4-51`; `app/core/codes.py:38-64`; `app/core/validate.py:88-110`; `tests/test_codes.py:14-53`; `tests/test_validate.py:76-110` | Tenant values are customer-specific; aliases make errors actionable |
| M6 | Target selection, default first target, auto-map on load/target change, target switch invalidates validation and drops fields the new target lacks | `app/ui/main_window.py:79-81`, `app/ui/main_window.py:332-334`; `app/core/session.py:63-79`; `tests/test_session.py:46-52`, `tests/test_session.py:129-137` | Consultants switch targets per file; stale mappings/validation are dangerous |
| M7 | Manual mapping with field metadata and missing-required visibility; only mapped columns are exported | `app/ui/main_window.py:561-614`; `app/core/mapping.py:43-51`; `tests/test_session.py:148-154`, `tests/test_session.py:171-179` | Real legacy headers rarely match perfectly; the user must be able to correct |
| M8 | Eight recipe operations, apply, skip bad steps, per-cell before/after notes, dedupe counts, undo/reorder, recipe save/load | `app/core/transforms.py:30-211`; `app/ui/step_dialog.py:7-188`; `tests/test_source_row.py:21-124`; `tests/test_session.py:108-126`, `tests/test_session.py:157-168` | Cleansing is the core value; silent skips or changed semantics alter output |
| M9 | Target-driven validation: missing required columns, mandatory blanks, lengths, declared code tables, email, source row/field/target/stage/severity, `prepare` before `check` | `app/core/validate.py:16-125`; `app/core/issues.py:41-110`; `tests/test_validate.py:46-180` | This is the MI-aware contract that makes the output loadable |
| M10 | Validation invalidation after any data/recipe/mapping/target change; export and add-to-migration require a validated frame | `app/core/session.py:115-142`, `app/core/session.py:177-179`, `app/core/session.py:196-201`; `tests/test_session.py:85-126`, `tests/test_session.py:139-145` | Prevents exporting stale data, a named release risk in `BUILD_PLAN.md:574` |
| M11 | Migration set: add/replace by target, explicit remove/clear, template load order, migration survives opening another file | `app/core/migration.py:34-57`; `app/core/session.py:196-201`; `tests/test_migration.py:38-54`, `tests/test_migration.py:186-196`; `tests/test_session.py:181-189` | Multi-target migrations are the core release-1 job |
| M12 | Cross-target checks from template declarations: missing parent warn, missing key warn, orphan error with composite key/source row | `app/core/migration.py:59-113`; `tests/test_migration.py:57-142`, `tests/test_migration.py:199-206` | Parent/child integrity is the main migration-set value |
| M13 | Current-target export of `M3_READY_*.csv`, `ERRORS_*.xlsx`, `MAP_*.json`, `RECIPE_*.json` | `app/core/session.py:177-194`; `tests/test_session.py:55-79` | Established artifact contract and filenames |
| M14 | Migration export of one `M3_READY_<target>.csv` per member plus `ERRORS_MIGRATION.xlsx` | `app/core/migration.py:115-127`; `tests/test_migration.py:165-183` | The handoff artifact to EVS100 is CSV-based (issue #1; #6 decides upload) |
| M15 | ERRORS legacy columns `row, field, issue, value, stage, severity, target`; source row blank only for column-level/dedupe | `app/core/issues.py:54`, `app/core/issues.py:100-110`; `tests/test_issues.py:44-51`, `tests/test_issues.py:82-92` | This is the audit interface users already know |
| M16 | No `src_row` in user-facing CSV; source file never modified | `app/core/session.py:184-189`; `app/core/migration.py:120-126`; `tests/test_migration.py:175-177`; `BUILD_PLAN.md:559` | The ready file must match the MI import contract |
| M17 | Settings survive restart; recent files newest-first, max 10, existing only; if AI remains, test does not save | `app/core/settings.py:58-82`; `tests/test_settings.py:64-125`; `app/core/ai_assist.py:80-82` | Repeat use and safe testing; low risk but user-visible |
| M18 | Tenant code-table changes affect validation without code changes (a reload may be required) | `app/core/targets.py:81-95`; `tests/test_targets.py:96-104` | Tenant-specific FACI/WHLO/UNMS/CSCD/CUCD are required for real data |

### 7.2 Can simplify (preserve outcome, reduce surface)

| # | Current behavior | Evidence | Recommended simplification |
|---:|---|---|---|
| S1 | Source profile with rows, missing, missing %, unique, dups, whitespace issues, sample values; 0–100 score/grade | `app/core/profile.py:7-28`; `app/core/score.py:17-80`; `app/ui/main_window.py:258-277` | Keep column completeness, unique/duplicate counts, and samples. Drop or repair `whitespace_issues` (always zero after load) and consider an advisory issue summary instead of a grade. |
| S2 | Recipe UI with IDs, enabled flags, dropdown metadata, AI buttons, undo/move | `app/ui/main_window.py:138-183`, `app/ui/main_window.py:336-398`; `app/ui/step_dialog.py:19-188` | Keep add/edit/delete/order/apply/save/load and the eight ops. IDs/enabled/AI buttons are not migration semantics; a simpler editor is fine. |
| S3 | Heuristic auto-map with aliases and substring matching | `app/core/mapping.py:21-40` | Keep manual mapping and a one-click suggestion. Do not promise perfect auto-map; it misses common customer fields. |
| S4 | File settings at repo root, env overrides, theme, AI key | `app/core/settings.py:17-86`; `app/ui/settings_dialog.py:11-82` | Move to app data, keep recent files and explicit AI test. Drop env overrides/theme from the user surface; secure the key separately. |
| S5 | Four-file current export including MAP/RECIPE sidecars | `app/core/session.py:177-194` | Keep M3_READY + ERRORS as the load contract; make MAP/RECIPE optional or part of a project artifact. |
| S6 | Migration members are silent snapshots with no source metadata | `app/core/migration.py:27-37`; `app/core/session.py:196-201` | Mark members stale when the open file changes, or provide explicit “update member”. Add source provenance as a new release-1 capability. |
| S7 | Preview 500 rows, validation issues 1000, migration issues 2000, severity filter | `app/ui/main_window.py:319`, `app/ui/main_window.py:659-666`, `app/ui/main_window.py:691` | Paginate/virtualize in the Tauri UI; the exact cap is not parity. Keep the severity filter and issue counts. |
| S8 | Target display name is the template filename (`MMS200_Basic.json`) | `app/core/targets.py:86-92`; `app/core/migration.py:121` | Keep a stable target ID for audit; display a friendly label. Do not let labels drift between old and new ERRORS without a mapping. |
| S9 | Tenant codes edited in `templates/code_tables.json`, cached until restart | `app/core/targets.py:64-95`; no UI `reload` call | Provide a supported reload/settings path. The file mechanism itself is not parity. |
| S10 | Excel first sheet only | `app/core/io.py:42-44` | Keep first-sheet default; add sheet selection if real workbooks need it. |
| S11 | Plain Excel ERRORS export | `app/core/session.py:188-190`; `app/core/migration.py:124-126` | Freeze header/add filter/format severity if useful; column contract is what matters. |
| S12 | Customer ALCU derivation only when YREF and ALCU columns exist | `app/core/validate.py:26-30`; `tests/test_validate.py:148-163` | Preserve the derived value rule; implementation can be simplified. Do not infer a full CUNO autonumber from this code (§8.2). |

### 7.3 Should drop from release-1 parity

| # | Behavior | Evidence | Reason |
|---:|---|---|---|
| D1 | PySide6 desktop shell and its four-tab layout | `app/ui/main_window.py:66-250`; issue #1 notes “converge on Tauri; do not continue the Python UI as the product shell” | The product direction is Tauri; this is an implementation shell, not migration semantics |
| D2 | AI mapping/recipe assistant as a release-1 gate item | `app/core/ai_assist.py:85-131`; `app/ui/main_window.py:435-502` | Optional, network-dependent, and not needed to produce or validate a load file. If kept, make it an explicit optional feature with secure settings. |
| D3 | Theme setting and theme-aware palette | `app/core/settings.py:17-23`; `app/ui/main_window.py:19-35`, `app/ui/main_window.py:399-406` | Cosmetic; no migration outcome |
| D4 | Cloud browser-session connection prototype | `src-tauri/src/m3_prototype.rs:1-5`, `src-tauri/src/m3_prototype.rs:160-367`; removed on `main` by `8f8d201` | Superseded by ION API Authorized App; not a release-1 authentication design |
| D5 | The claim that “autonumber CUNO, legacy no → YREF” and duplicate/key-space checks are existing behavior | `README.md:22`; `app/core/targets.py:48-61`; `app/core/validate.py:67-86`; no `"rule"` in `templates/` | Drop the claim; implement the intent deliberately (likely yes for real customer loads and duplicate keys) rather than copying dead behavior. |
| D6 | `whitespace_issues` profile metric | `app/core/io.py:49-50`; `app/core/profile.py:15-16`; `tests/test_profile.py:16-21` | Always zero on loaded data because the loader trims first; misleading in the profile UI |
| D7 | Plaintext AI key in repository-root `.settings.json` | `app/core/settings.py:7-8`, `app/core/settings.py:28-30`; `.gitignore:1-3` | Security debt; release-1 credentials belong in a supported secure store, not parity |
| D8 | Repository-root `recipes/` default paths and environment overrides as product behavior | `app/ui/main_window.py:528-544`, `app/ui/main_window.py:624-638`; `app/core/settings.py:49-56` | Development conveniences; not migration semantics |
| D9 | `.json` suffix as the user-facing target label | `app/core/targets.py:86-92`; `app/core/migration.py:121` | Keep a stable ID, but do not make file extensions part of the consultant-facing vocabulary |
| D10 | Unused `derive` stage and dead template metadata (`autonumber`, `legacy_map`, scalar CONO/DIVI) as if they were behavior | `GLOSSARY.md:16`; `app/core/validate.py:26-30`; `app/core/targets.py:44-47`; `templates/code_tables.json:2-3` | Current code does not produce `derive` issues or use those values; either implement or remove from the parity story |

---

## 8. Defects and contradictions that must be resolved before a parity gate

These are not “drop” decisions; they are places where the current behavior is inconsistent with its own documentation or with a sane release-1 expectation.

### 8.1 Duplicate-key and key-space checks are unreachable in shipped templates

`check()` only looks at duplicate/spaces when `spec["rule"] == "upper_nospace_unique"` (`app/core/validate.py:67-86`). No shipped template has a `rule` key (verified by text search across `templates/`), so the checks never run for real targets. The only test is synthetic (`tests/test_validate.py:8-12`, `tests/test_validate.py:69-73`). The Tauri prototype, by contrast, flags duplicates unconditionally (`src-tauri/src/inspection.rs:105-113`).

**Recommendation:** decide whether MI keys should always be checked for duplicates/spaces or only when a template declares a rule. For release 1, duplicate keys are a real migration defect; the likely answer is to enable the check for all declared `keys`, then update the Python baseline and tests. Do not claim parity on the current dead path.

### 8.2 CUNO autonumber / legacy YREF mapping is documented but not implemented

`CRS610.json` declares `"autonumber": true` and `"legacy_map": {"legacy_CUNO": "YREF", "ALCU": "YREF[:10]"}` (`templates/CRS610.json:15-19`). `Target.from_template()` ignores both keys (`app/core/targets.py:48-61`). `prepare()` only copies the first 10 characters of `YREF` into an empty `ALCU`; it does not create `YREF` from a legacy customer number, does not generate `CUNO`, and does not make `CUNO` required (`app/core/validate.py:26-30`, `app/core/validate.py:49-53`). `README.md:22` claims the full behavior.

**Recommendation:** treat full customer identity handling as a release-1 decision (#7/#10), not as existing parity. A real CRS610 load needs a defined CUNO policy and a YREF/ALCU rule; the Python code only supplies the ALCU mirror.

### 8.3 CONO/DIVI tenant context is in the code table but unused

`code_tables.json` has scalar `CONO="001"` and `DIVI="001"` (`templates/code_tables.json:2-3`). `Target.from_template()` explicitly skips scalar entries (`app/core/targets.py:44-47`). No prepare/validate/export code reads them, so generated CSVs contain CONO/DIVI only if the source mapped them. Tests do not assert injection.

**Recommendation:** decide whether release 1 fills company/division from tenant context, from the source, or from ION API. Do not describe the current scalar entries as functioning defaults.

### 8.4 Profile whitespace metric is always zero after load

The loader trims every value (`app/core/io.py:49-50`), then `profile_df()` counts cells where `s != s.str.strip()` (`app/core/profile.py:15-16`). For any frame that came through `load_table()`, the count is zero. The profile test uses a raw DataFrame, not the loader (`tests/test_profile.py:6-21`).

**Recommendation:** drop the metric or move whitespace detection before the loader trim. It is not a parity signal today.

### 8.5 Recipe changes and dedupe row detail disappear before export

`Session.apply_recipe()` returns notes but stores only `cleaned` and invalidates `issues` (`app/core/session.py:115-120`). `Session.validate()` replaces `issues` with check results (`app/core/session.py:123-133`). `Session.export()` writes `self.issues` (`app/core/session.py:188-190`). Dedupe emits only counts (`app/core/transforms.py:146-158`). Therefore `ERRORS_*.xlsx` contains no recipe `changed`/`skipped`/`deduped` records, and dropped rows cannot be traced.

**Recommendation:** release 1 should retain the full issue log across stages (or write a separate audit sheet/log) before validation/export. If the product promises “ERRORS is the audit”, this is a blocker, not a simplification.

### 8.6 ERRORS `value` loses the new value for changes

`Issue.value` prefers `before` (`app/core/issues.py:80-85`), and the legacy projection has no `after` column (`app/core/issues.py:100-110`). A `changed` row shows the old value; the new value exists only in the in-memory full frame.

**Recommendation:** keep the legacy columns for compatibility, but include `before` and `after` in the release-1 audit artifact, or add an audit sheet. A consultant cannot verify a correction from only the old value.

### 8.7 Migration members have no provenance and no staleness signal

`MigrationSet` stores frames and targets only (`app/core/migration.py:27-37`). `Session.add_to_migration()` copies the current clean frame (`app/core/session.py:196-201`). If the user edits and validates again, the member remains the old snapshot until re-added. Export names use the target, not the source (`app/core/migration.py:120-123`).

**Recommendation:** decide the release-1 project model (#7/#9/#11): source path, recipe/mapping version, timestamp, and staleness are needed for audit and resume. Do not assume the Python snapshot semantics are sufficient.

### 8.8 Auto-map misses common customer fields and can produce surprising substring matches

On a typical customer header set (`CUSTNO, NAME, STREET, COUNTRY, TYPE`), `NAME`, `STREET`, and `TYPE` remain unmapped; on an MMS200 target, `DESC` maps to `ITDS` through the alias table. The alias table has `CUSTOMER -> CUNO` but no `NAME -> CUNM` or `STREET -> CUA1` (`app/core/mapping.py:7-14`). Substring matching can map a column because one normalized name contains another (`app/core/mapping.py:33-39`).

**Recommendation:** treat auto-map as a suggestion; preserve manual override and missing-required visibility. Add customer-specific suggestions only with tests.

### 8.9 No UI reload for tenant code-table changes

`Targets.reload()` exists and is tested (`app/core/targets.py:72-74`; `tests/test_targets.py:63-71`), but the window never calls it. A consultant who edits `code_tables.json` must restart the app. The README’s “edit per tenant” instruction (`README.md:18`) understates this.

**Recommendation:** provide an explicit reload or settings path; otherwise document restart as a limitation. This is a mechanism simplification, not a migration semantic.

### 8.10 Duplicate target mappings can create duplicate columns

`apply_mapping()` renames all mapped columns and then uppercases; if two source columns map to `CUNO`, the result has two `CUNO` columns (`app/core/mapping.py:43-51`). `check()` assumes `df[name]` is a Series; duplicate labels return a DataFrame and can break checks. The UI does not prevent the choice.

**Recommendation:** validate mapping uniqueness per target field before applying, or define deterministic last-one-wins. Add a test.

### 8.11 Export is not gated on error count

As noted in §3.5, `Session.export()` requires validation but not zero errors (`app/core/session.py:177-179`); `MigrationSet.export()` does not check issues at all (`app/core/migration.py:115-127`). This is permissive by design today.

**Recommendation:** #10 should decide whether release 1 blocks export on error-severity issues, requires acknowledgment, or preserves permissive export. If it changes, make the change explicit in the workflow (#7) and UI.

### 8.12 Tauri prototype is not a substitute for the Python behavior

The current Tauri validator hard-codes ITNO/DESC/FACI and a 10/40 length pair that does not match the MMS200 templates (`src-tauri/src/inspection.rs:60-137`; `templates/MMS200_Basic.json` field lengths). The adapter renumbers `src_row` after dropping empty rows (`python_adapter/adapter.py:42-44`), while Python preserves gaps (`tests/test_io.py:20-28`). Using the prototype output as a parity oracle would encode different behavior.

**Recommendation:** build release-1 contract tests from the Python fixtures, not from the prototype’s hard-coded sample behavior.

---

## 9. Release-1 parity gate recommendation

This is a recommendation for #10 to decide, not a product-direction decision.

### 9.1 Recommended mandatory gate before a real migration

1. **Input:** a real CSV and a real XLSX load with text intact (leading zeros, accents, duplicate headers, empty rows); source row identity survives dedupe and points to the original data row.
2. **Catalogue:** all six targets load in order with the field names, lengths, required flags, defaults, and code tables in §4; MMS200 defaults do not leak to CRS/PDS.
3. **Cleanse:** all eight operations produce the same cell values and before/after notes as Python on shared fixtures; bad steps skip rather than crash; recipe save/load round-trips.
4. **Mapping:** manual mapping works with missing-required visibility; auto-map may differ but never blocks a manual correction; only mapped columns are exported.
5. **Validation:** every issue kind/severity/stage and source row matches Python on the same prepared frame; code-table edits change results; CUNO/ALCU and default behavior is explicitly decided (not assumed).
6. **Migration:** add MMS200 Basic, Fac, Whs, and PDS001; verify load order, parent/child orphans, composite `FACI+ITNO`, missing parent warn, missing key warn; opening a new file preserves the set.
7. **Export:** compare `M3_READY` CSV columns/values and `ERRORS` rows/columns against Python; no `src_row` in CSV; migration export writes one CSV per member plus combined ERRORS; recipe/dedupe audit is either present and documented or explicitly out of scope.
8. **Settings/recent:** settings and recent files survive restart; AI test does not mutate settings if AI remains.

### 9.2 Recommended not to make parity blockers

- Profile score/grade and the whitespace metric (advisory).
- Preview/table limits, severity filter presentation, Excel formatting.
- MAP/RECIPE sidecar files (useful, but not required to load).
- Auto-map quality (manual mapping is the contract).
- AI mapping/recipe, theme, vendor defaults.
- Python UI layout and PySide6 behavior.

### 9.3 Recommended to drop or explicitly defer

- The Python UI shell as product shell (already the map direction).
- AI and theme from release-1 parity.
- The cloud browser-session authentication spike.
- Phantom CUNO/YREF and dead duplicate/space behavior as “existing behavior”; replace with a deliberate rule or remove the claim.
- Plaintext settings/credential storage.

### 9.4 New release-1 capabilities that are not Python parity

These appear in issue #1 and `BUILD_PLAN.md` but have no Python implementation:

- ION API Authorized App authentication and tenant context.
- Live MI metadata validation and an offline metadata cache.
- EVS100 handoff/upload and load status.
- Project persistence, migration resume, naming/versioning, and team handoff.
- A secure credential store.

They should be tracked as release-1 additions, not counted as “Python parity”. The parity gate should not be declared complete merely because the Tauri shell can load a CSV; that is Phase 1 evidence, not migration parity (`docs/phase1-results.md:88-100`; `BUILD_PLAN.md:580-593`).

### 9.5 Acceptance evidence to request from the parity work

- A shared golden fixture set: source CSV, source XLSX, expected mapped/cleaned table, expected issue records, expected `M3_READY` CSV, expected `ERRORS` rows; compare Python and Tauri outputs directly.
- At least one end-to-end migration fixture with Basic → Fac → Whs and PDS001, plus CRS610/CRS620 single-target fixtures.
- Tests for each issue kind, including duplicate/spaces on real targets once the rule is decided.
- Tests for recipe notes surviving to audit, dedupe source-row provenance, mapping duplicate prevention, Excel load, and export with/without errors.
- A documented decision for the open items in §8 (CUNO policy, CONO/DIVI, error blocking, migration provenance/staleness).

---

## 10. Source index

Python application (branch `main`, `5e1b15b`):

- `app/core/io.py` — CSV/Excel load, header normalization, `src_row`
- `app/core/session.py` — file pipeline, invalidation, export, migration add
- `app/core/targets.py` — six-target catalogue, defaults, code columns
- `app/core/mapping.py` — alias/auto-map, apply/save/load mapping
- `app/core/transforms.py` — eight recipe operations, issues, skip behavior
- `app/core/validate.py` — `prepare`/`check`, defaults, CUNO/ALCU, code/email checks
- `app/core/issues.py` — issue kinds/severities, legacy ERRORS projection
- `app/core/migration.py` — migration set, load order, cross-checks, export
- `app/core/codes.py` — alias vocabulary, column-domain map
- `app/core/settings.py` — settings file, env overrides, recent files
- `app/core/ai_assist.py` — optional AI map/recipe, settings
- `app/core/profile.py`, `app/core/score.py` — profile/score
- `app/ui/main_window.py`, `app/ui/step_dialog.py`, `app/ui/settings_dialog.py` — PySide6 UI
- `templates/*.json`, `templates/code_tables.json` — target metadata, defaults, code lists, aliases
- `tests/*` — 104 tests
- `README.md`, `GLOSSARY.md`, `BUILD_PLAN.md` — documented vocabulary, workflow, and plan

Tauri prototype:

- `python_adapter/adapter.py` — CSV-only adapter, Parquet, `src_row`
- `src-tauri/src/inspection.rs` — hard-coded prototype validation
- `src-tauri/src/adapter.rs` — persistent sidecar protocol
- `src-tauri/src/lib.rs` — inspect commands; dev-only ION/metadata handlers on `main`
- `src/routes/+page.svelte` — preview/issues UI; dev-only connection/metadata panels
- `src-tauri/src/m3_prototype.rs` — experimental cloud browser-session spike (current branch)
- `src-tauri/src/ionapi_prototype.rs` — ION API + metadata prototype (main)
- `docs/phase1-results.md`, `docs/ionapi-connection-results.md` — packaging/connection evidence
- `src-tauri/capabilities/default.json` — file dialogs only; no shell/fs permission exposed to the webview
- `BUILD_PLAN.md` — phased plan and release-1 definition of done

---

*Prepared for Wayfinder ticket #4. This is a behavior inventory and recommendation; it does not close #10 or decide the release-1 product boundary.*
