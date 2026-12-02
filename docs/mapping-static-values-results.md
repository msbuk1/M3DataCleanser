# Mapping static values

**Date:** 2026-12-01
**Scope:** Map & validate

## Change

A target field can now be mapped to a fixed value instead of a source column.

- The mapping model has a separate `static_values` map: target field → fixed
  value. Source-column mappings remain in `mappings`; a field cannot be in
  both.
- The field editor adds a **Static value…** option to the source-column
  selector. Choosing it shows a fixed-value input under the selector.
- Static values are applied to every row during validation and generation.
  They count toward mapped/required totals and can satisfy required fields.
- `CONO` and `DIVI` remain context fields and cannot be set as static values
  from the mapping editor.
- Static values preserve their case; source-column names are still normalized
  uppercase. Empty static values are dropped on save.
- Suggested mapping preserves existing static values and removes suggestions
  for those fields.

## Verification

- `cargo test`: **141 passed** (new static-value validation test and mapping
  round-trip coverage).
- Live UI check on CRS610: selecting **Static value…** for `CSCD`, entering
  `GB`, showed the fixed-value input and incremented the mapped count. Clearing
  the selector removed it. No mapping was saved during the check.
- `svelte-check`: 0 errors, 0 warnings.

## Related fix

The empty mapping screen was caused by the live contract omitting an empty
`metadata_drift` array; the panel read `.length` unconditionally and threw. It
now uses `contractView.drift` with a guard, so live MI snapshots render the
field table normally.
