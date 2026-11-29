# Slice 3 — Cleansing plan, conversion tables, and column trace

**Date:** 2026-11-29  
**Branch:** `prototype/cleansing-plan` (uncommitted working tree)  
**Status:** local implementation, app flow, and installer verified; clean-VM checks are tracked below.

## Delivered

### Rust cleansing plan

- `CleansingPlan` and `PlanStep` in `src-tauri/src/plan.rs`: ordered steps, enable/disable, parameters, notes, schema/version, and timestamps.
- Validation covers every supported operation, required columns, duplicate step IDs, parameter types, lookup tables, truncate lengths, and dedupe shape. Unknown operations are rejected at save; a hand-edited plan that reaches the adapter is skipped, not fatal.
- Plan files live at `<project>/plans/<target-run-id>.json`. Save increments the version, writes atomically, and moves the target run to `in-progress`.
- Commands: `plan_get`, `plan_save`, `plan_apply`, `plan_page`, `plan_trace_page`.

### Adapter recipes

- `python_adapter/recipes.py` executes all eight legacy operations plus `truncate`, `pattern`, `fill`, and conversion-table `lookup`.
- The eight legacy operations are parity-tested against `app/core/transforms.py` on shared data: final values, `src_row`, issue rows, before/after values, and dedupe notes match.
- Each step reports rows before/after, changed cells, removed rows, skipped steps, unmapped values, and over-length target values. Bad steps become `skipped` issues instead of raising.
- Full changed-cell issues are written to `issues.parquet`; a wide trace Parquet contains `src_row` and raw → each applied step for the selected column.
- Dedupe preserves `src_row`; removed rows remain in the trace with blank later stages.
- Plan application writes cleaned Parquet with `src_row` first, issues Parquet, and an optional trace Parquet.

### Conversion tables

- Curated shared tables are built from `templates/code_tables.json` aliases:
  - country, currency, units of measure, status, payment terms, account types;
  - facility and warehouse identity tables;
  - duplicate CSCD/CUCD/UNMS reference tables are suppressed in favour of the alias-backed tables.
- Project custom tables are imported from a two-column CSV (source, target) and stored under `<project>/conversions/`.
- Domain target lengths seed over-length checks: country/currency/UoM/payment/facility/warehouse 3, status 2, account 10.
- Coverage reports distinct source values, mapped/unmapped counts, mapped %, up to 100 unmapped values, and distinct over-length mapped targets.
- Over-length mappings are surfaced as **Blocks approval** in the plan summary and table coverage. The approval gate itself is Slice 8.

### Workbench UI

- Each linked target card now has **Open source** and **Open plan**.
- The plan panel has:
  - a searchable 12-action palette;
  - ordered plan steps with enable/disable, up/down reorder, and remove;
  - a step inspector for label, column, operation parameters, notes, and conversion tables;
  - per-step changed/removed/skipped badges;
  - raw → each applied step → final column trace, paged by `src_row`;
  - cleaned-table preview, 50 rows per page;
  - a conversion-table browser with mappings, scope, source kind, target length, source coverage, unmapped values, and over-length values;
  - CSV conversion-table import and project custom-table removal.
- Plan results are invalidated in the UI when the plan is saved; Apply saves dirty changes first, then re-applies.
- Plan cache is keyed by source SHA-256, plan version/content, and conversion tables, under a versioned app-cache directory. Bumping the cache version forces a reapply after recipe changes.

## Verification

- `python -m pytest`: **125 passed**.
- `cargo test --manifest-path src-tauri/Cargo.toml`: **39 passed**.
- `npm.cmd run check`: **0 errors, 0 warnings**.
- `npm.cmd run build`: passes.

### Real Tauri flow through WebView2

- Created a project with MMS200 Basic and Facility targets.
- Imported a 3-row supplier-group CSV as a project custom table.
- Curated payment coverage: 4 distinct values, 4 mapped, 100%, over-length values `NET30` and `NET60`.
- Saved a 12-step plan covering trim, title case, find/replace, number and date normalization, three lookups, phone E.164, fill blanks, and dedupe.
- Applied the plan with a NAME trace:
  - 4 rows before, 3 after, 1 removed, 30 changed cells;
  - 13 trace stages: Raw + 12 steps;
  - cleaned preview values matched: `A001/A002/B001`, `Acme Ltd/Acme Ltd/Boreal Ab`, `US/US/SE`, `NET30/NET30/NET60`, `N01/N03/N01`, all blank groups filled;
  - trace raw `"  ACME  LTD "` → final `"Acme Ltd"`; the removed duplicate row is blank after dedupe.
- The plan summary reports **Blocks approval** with 2 over-length values (NET30, NET60).
- A 10,000-row plan with trim + country lookup applied with an ITNO trace in **2.9 seconds**.
- UI action flow: added a trim step, edited its label and column, added truncate, reordered, disabled, removed, and saved five plan versions. A plan containing a disabled step applies with a complete disabled-step summary; this regression was found during the UI pass and is covered by a Python test.
- Sidecar: **60.64 MiB**, includes `openpyxl` and `recipes`, and contains no PySide/Qt modules.

### Installer

| Artifact | Size | SHA-256 |
|---|---:|---|
| `M3 Migration Workbench_0.1.0_x64-setup.exe` | 64.77 MiB | `87029D528D374AA288D67654313D1B0526A7F519C231697195F63A0336FB9B38` |
| `m3-data-cleanser.exe` | 18.98 MiB | `EB6AC12AF3ED0BC1967F59F9B7A8CB4061B42C7A33A428C006EE397157D5FE8F` |
| `data-cleanser.exe` (sidecar) | 60.64 MiB | `33702F7C3C685FF222872CF33ACE9CB29EF00591F743399B73C1642E4C3D2FEA` |

`npm.cmd run bundle:smoke` passed:

- silent install under `%LOCALAPPDATA%\M3 Migration Workbench`;
- installed sidecar answered `ping`, read the bundled `items.csv`, and applied a trim plan to cleaned/issues Parquet;
- window title `M3 Migration Workbench`;
- bundled sample and target catalogue present;
- silent uninstall passed.

## Pending

- Approval blocking is surfaced but the actual approval gate is Slice 8.
- Live `CSYTAB`/`CSYPAR`/dedicated-table/MI conversion sources arrive with the tenant metadata snapshot in Slice 6. Slice 3 implements the shared curated layer and project custom CSV tables; `source_kind` and `scope` are already carried through the model and UI.
- Conversion coverage is computed against raw source values, not the exact value entering a lookup step after earlier recipes. Step summaries carry the step-stage unmapped values; upstream-stage coverage remains a Slice 4 improvement.
- Reordering uses up/down buttons; drag-and-drop is not implemented.
- Plan application cache accumulates under app-cache `plans/v3`; retention/cleanup belongs with Settings diagnostics.
- Native file-picker click-through for conversion CSV import; the command path is exercised.
- Clean Windows VM and WebView2-absent checks remain in Slice 10.

## Next

Slice 4 — mapping and validation:

- map source columns to MI input fields, including required fields and duplicate-target rejection;
- validate against MI metadata with issue kinds, `src_row`, and the ERRORS/Audit exports;
- carry recipe changes and dedupe rows into the audit projection;
- extend the Python/Tauri golden comparison to issues and generated files;
- use the over-length conversion signal in the approval gate.
