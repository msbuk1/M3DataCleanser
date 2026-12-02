# Customer and supplier address targets

**Date:** 2026-12-01
**Scope:** two additional curated targets, addresses only

## Targets

| File | Label | MI transaction | Fields | Required | Keys |
|---|---|---|---|---:|---|
| `CRS610_Address.json` | CRS610 · Customer Address | `CRS610MI/AddAddress` | 48 | 7 | `CUNO`, `ADRT`, `ADID` |
| `CRS620_Address.json` | CRS620 · Supplier Address | `CRS620MI/AddAddress` | 25 | 3 | `SUNO`, `ADTE`, `ADID` |

Field contracts were generated from the live MI input metadata
(`MRS001MI/LstAdtFieldInf`, `TRTP=I`) on company 750. The MI mandatory flag
became the target `required` flag.

- Customer address: `CUNO`, `ADRT`, `ADID`, `CUA1`, `PONO`, `CSCD`, and `TOWN`
  are required.
- Supplier address: `SUNO`, `ADTE`, and `CSCD` are required; `ADID` is optional
  in MI.
- Customer addresses keep `DIVI` blank, like the customer header.
- `order` is 7 for customer address and 8 for supplier address.

Both targets declare a parent cross-check:

```json
{ "parent": "CRS610", "parent_keys": ["CUNO"], "child_keys": ["CUNO"] }
{ "parent": "CRS620", "parent_keys": ["SUNO"], "child_keys": ["SUNO"] }
```

## Catalogue behaviour

- Target labels are now read from the JSON `label` field, with the old
  hardcoded labels as fallback. This avoids another Rust edit for every new
  target.
- `target_list` now returns eight targets in order, with the two address
  targets last.
- `target_contract` loads 48 and 25 fields and the expected keys and
  cross-checks.
- The project **Add target** selector shows the addresses; `CRS610` is absent
  from the test project because it is already loaded.

## Country codes

The curated `CSCD` list was a five-country sample, so valid ISO codes such as
`FR`, `CA`, and `AU` were reported as `bad_code` errors. `templates/code_tables.json`
now carries the full ISO 3166-1 alpha-2 set (249 codes), matching the M3
country table in Metadata Publisher. MI defines `CSCD` as three characters;
the values are two-letter codes, so the field length is not the cause of the
false errors.

Re-validating the 246-row customer source produced **0 issues**; the 48
previous `bad_code` errors on `FR`, `CA`, and `AU` are gone.

## Not yet verified

- No address source has been linked, mapped, or validated yet.
- No live `AddAddress` call has been made. Upload remains blocked by the
  file-API 403; the address targets are currently preparation/validation only.
- Supplier `ADID` is optional in MI; duplicate detection for blank address
  numbers needs a live fixture.
