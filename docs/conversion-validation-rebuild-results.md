# Dynamic code validation and M3 conversion-table rebuild

**Date:** 2026-12-02
**Branch:** `prototype/cleansing-plan`
**Scope:** Map & validate, conversion tables, Settings

## Dynamic validation

Code validation no longer trusts only the bundled `code_tables.json` sample.

- For a declared code field such as `CSCD` or `UNMS`, the allowed set is the
  curated contract values **plus every target value** in the conversion tables
  whose domain matches the field.
- Conversion domains are canonicalised, so `UNMS`, `UNIT`, and `uom` resolve to
  the same domain. The same applies to `CSCD`/`country` and `CUCD`/`currency`.
- A field mapped to a static value or a source column now passes when the value
  was added to a project conversion table. Source (`from`) aliases are still
  not accepted on their own; the plan lookup step must produce the target code.
- Validation records a conversion-table fingerprint. Editing or rebuilding a
  table marks the previous validation result stale, so approval and export
  cannot use code rules that no longer match.

## M3 rebuild

- Project tables can store an `stco` (CSYTAB code type) and a `synced_at`
  timestamp. The M3 provenance (`source_kind = "m3"`) is preserved when a table
  is edited or reloaded.
- **Plan → Tables → Rebuild from M3** opens the existing sync screen with the
  table's code type pre-filled. The user can change the `STCO` key, read the
  CSYTAB page, review it, and rebuild the same project table in place.
- **Settings → Conversion tables → Rebuild M3 tables** rebuilds every
  M3-synced table in the open project. One failed code list is reported without
  stopping the others.
- Rebuild reads `CRS175MI/LstGeneralCode` with `CONO` and `maxrecs` in the path
  and `STCO` in the query. It never issues Add/Change transactions.
- The project binding, connected host/tenant, and connected company must match
  before a rebuild; cross-tenant snapshots are rejected.
- Rebuild keeps the first 500 values and records that limit when more exist.
- Legacy tables whose id starts with `custom-m3-` are recognised even when they
  were saved before the `stco` field existed.
- Units of measure use the CSYTAB key `UNIT`; `UNMS` is the target field name.

## Verification

- `cargo test`: **147 passed**, including:
  - project conversion targets extend the allowed codes while aliases remain
    rejected;
  - M3 rebuild keeps table identity and replaces mappings;
  - legacy `custom-m3-*` tables resolve their STCO;
  - saving an M3 table preserves provenance;
  - the conversion fingerprint changes when a target changes.
- `python -m pytest`: **129 passed**.
- `svelte-check`: 0 errors, 0 warnings.

## Live checks

- Mapping & validation opened the 246-row customer source and re-validated with
  **0 issues** after the conversion fingerprint change.
- A temporary project table declaring the synthetic target `ZZ` was added, and
  `CSCD` was mapped to the static value `ZZ`. Validation passed with **0
  issues**, proving the allowed set follows the project table. The table was
  removed and `CSCD` restored to its source column; validation passed again.
- Settings showed the conversion-table card with both project tables and their
  `STCO` values. The rebuild button was correctly disabled while signed out.
- Plan → Tables → **Rebuild from M3** opened with `CSCD` and the table name
  pre-filled. Reading while signed out returned a clear connection error.
- Live CSYTAB rebuild still requires an interactive sign-in; the dev app was
  restarted for this change, so the in-memory token was cleared.
