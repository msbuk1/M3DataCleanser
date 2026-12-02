# Conversion tables: project editing and M3 sync

**Date:** 2026-12-01
**Branch:** `prototype/cleansing-plan`

## Management and linking

- **Linking:** select a Plan step of type **Map values** (`lookup`) or
  **Map code domain** (`map_codes`). The step inspector’s **Conversion table**
  dropdown stores the table id on that step. The Tables detail also has
  **Use in selected step**.
- **Maintenance:** Plan workspace → **Tables** tab. A **Conversion tables**
  button in the Plan header and a **Manage conversion tables →** link under the
  step’s table dropdown both open it.
- Shared/curated tables are bundled and read-only; **Edit as project copy**
  creates a project table. Project tables live in `<project>/conversions/` and
  are edited in place, imported from CSV, or synced from M3.
- There is no separate global maintenance screen; the Tables tab is scoped to
  the open project/target run. A future top-level screen would need a
  project-wide table view.

## Editing

- Added `conversion_save`, a project-scoped save command. Curated tables are
  read-only; editing one creates a project copy with a new `custom-*` id and
  records the origin in `source_label`.
- Project tables are edited in place: name, domain, target length, note, and
  the full from → to mapping list (add, edit, remove).
- Save trims keys and values, rejects empty one-sided rows, deduplicates by the
  normalized source key (last row wins), and writes atomically into the
  project's `conversions/` folder.
- The Plan **Tables** tab now has **Edit table** for project tables and
  **Edit as project copy** for curated tables. The editor is inline and keeps
  the table list hidden while editing.
- Verified in the dev app: saving a curated account table produced a project
  copy (9 tables), and removing it restored the original list (8 tables).

## M3 sync (design)

The generic source is **CRS175MI / `LstGeneralCode`**, which reads CSYTAB by
constant (`STCO`). The code list is not CRS075MI-specific: `STCO` selects the
domain, for example `CSCD` for countries, `TEPY` for payment terms, `CUCD` for
currencies, and `UNIT` for units of measure. CRS075MI remains the payment-term
maintenance program for due-date detail; the code and name come from CSYTAB.

Useful `STCO` keys:

| STCO | Meaning | Maintenance program |
|---|---|---|
| `CSCD` | Country code | CRS045 |
| `TEPY` | Payment terms | CRS075 |
| `CUCD` | Currency code | CRS055 |
| `UNIT` | Unit of measure | CRS050 |
| `MODL` | Delivery method | CRS070 |
| `TEDL` | Delivery terms (Incoterms) | CRS065 |
| `PYME` | Payment method | CRS076 |
| `LNCD` | System language | CRS010 |
| `CUGP` | Customer group | CRS090 |
| `ITGR` | Item group | CRS025 |
| `ITCL` | Product group | CRS035 |
| `ARCD` | Reason codes / transaction reasons | CRS105 |

Note: the target field for units of measure is `UNMS`, but the CSYTAB constant
is `UNIT`; the sync maps `UNIT` to the `uom` conversion domain.

A live sync:

1. Reads `CRS175MI/LstGeneralCode` with `CONO` and `maxrecs` in the path and
   `STCO` (plus a single-key `STKY` filter when supplied) in the query. The
   call is GET-only.
2. Pulls back **`STKY` (key value)** and the name from **`TX15`**, falling back
   to `TX40`; both prefixed (`CTTX15`/`CTTX40`) and unprefixed names are
   accepted.
3. Creates a project conversion table with `from = STKY`, `to = STKY`, and
   `note = name`. Re-syncing the same `STCO` updates the same project table
   (`custom-m3-<stco>`).
4. Records the tenant, `STCO`, program/transaction, maintenance program, date,
   and record count on the table's provenance.
5. Never calls Add/Change on CSYTAB; this is a read-only snapshot.

`STKY` is an exact key filter, not a continuation token. A full code type is
read with `maxrecs`; the sync uses a 500-row page and marks the table if a type
has more values than that. The curated code types are well below the cap
(countries 278, currencies 209, units 49, payment terms 14).

Live verification on `ICSGDENA002_DEV`, company 750:

- `TEPY`: 14 codes with names (`N30` → “30 days net”, etc.).
- `CSCD`: 278 codes, through `ZW` → “Zimbabwe”.
- `UNIT`: 49 codes, e.g. `BOX` → “Box”.
- `CUCD`: 209 codes.
- `ARCD`: M3 returns “Record does not exist” for company 750; the UI reports
  that no codes exist for the type instead of a generic failure.

This is still waiting on the interactive sign-in so the tenant transaction
catalog and read grant can be confirmed. The read contract is not declared yet;
the existing declared reads cover CRS610, CRS620, MMS200, and PDS001.

### Discovery status

The sync screen is live in **Plan → Tables → Sync from M3**: choose the `STCO`
code type, read the CSYTAB page, review `STKY`/name, and create a project table.

The saved `H5SDK_DEV.ionapi` is an **interactive SSO** credential. The release
connection keeps the bearer token in memory only, so a dev rebuild clears it and
requires sign-in again; the prototype connection page uses a separate auth
flow and is not a token cache.

An “M3 payment terms” project table with 14 TEPY values and their names was
created and verified in the test project.

## Checks

- `cargo test`: **140 passed** (two new conversion-save tests).
- `svelte-check`: 0 errors, 0 warnings.
- Frontend build passes.
- No installer rebuild.
