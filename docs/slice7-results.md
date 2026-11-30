# Slice 7 — read-only M3 record lookup

**Status:** locally implemented, packaged, and covered by contract tests. The live
tenant query is still pending read authorization and confirmation of the
tenant-specific transaction names. See **Live checklist** below.

**Outcome:** a consultant can answer "does this customer/item already exist?"
before a load, and "is it there?" after EVS100, without leaving the workbench and
without writing data.

---

## What landed

- Target metadata now declares its allowed read transactions in
  `templates/<target>.json` under `reads`.
- `Reference → M3 records` has:
  - a target selector and a declared-read selector;
  - inputs for the declared key (Get) or filter set (Lst);
  - company/division context from the project binding and target run;
  - paged results, an empty state, and clear permission/timeout errors;
  - a query header with host/tenant, company, division, scope,
    program/transaction, criteria, authenticated identity, timestamp, page, and
    row count.
- The Rust command accepts only `target_id` and a declared `read_id`. It never
  accepts a program or transaction name from the frontend, and it only issues
  `GET` requests.
- Results are session-only. No project file, evidence file, metadata cache, log,
  or export receives row values.

## Declared reads

| Target | Read | Kind | Transaction | Status |
|---|---|---|---|---|
| `CRS610` | Customer by number | Get | `CRS610MI/GetBasicData` | Standard M3 name |
| `CRS610` | Customers from number | Lst | `CRS610MI/LstByNumber` | Standard M3 name |
| `CRS620` | Supplier by number | Get | `CRS620MI/GetBasicData` | Provisional — confirm in MRS002 |
| `MMS200_Basic` | Item by number | Get | `MMS200MI/GetItmBasic` | Standard M3 name |
| `MMS200_Basic` | Items from number | Lst | `MMS200MI/LstItmBasic` | Standard M3 name |
| `MMS200_Fac` | Item facility record | Get | `MMS200MI/GetItmFac` | Standard M3 name |
| `MMS200_Whs` | Item warehouse record | Get | `MMS200MI/GetItmWhsBasic` | Standard M3 name |
| `PDS001_Header` | Product structure header | Get | `PDS001MI/Get` | Provisional — confirm in MRS002 |

"Standard M3 name" means the transaction is part of the normal M3 MI surface.
It does **not** mean the tenant has granted the signed-in user or integration
user access. Tenant authorization is checked on every live query. The two
provisional names must be confirmed in MRS002 before the pilot relies on them.

## Read contract rules

Each declaration is validated when the catalogue is loaded:

- the program must equal the target's own `mi_program`;
- the transaction must be a `Get*` or `Lst*` read (or exactly `Get`/`Lst`);
  `Add`, `Change`, `Delete`, and arbitrary names are rejected;
- every key, filter, paging field, and output must exist in the target contract;
- a Get declares at least one key and no filters/paging;
- a Lst declares filters and paging fields, but no keys;
- paging fields must be returned so the next-page key can be built;
- at most 12 output fields and 4 list filters;
- page size is capped at 100, with 50 as the default.

The URL is built with the declared fields only. Keys and filters are sent as
MI input fields; `CONO`, `DIVI`, and `LANC` are sent as MI context parameters.
`maxrecs` requests one extra row so the UI can tell whether another page exists.

## Paging

M3 list transactions page by key, not by row offset. The first page sends the
filter values. If more rows exist, the response returns the paging-field values
of the last row. **Next page** sends those values as the continuation; the
backend drops a repeated boundary row if M3 returns it. **Start over** returns
to the first page. Results are never cached, so a later page reflects the
tenant's current data.

## Security

- Only `GET` is exposed; there is no Add/Change path in the module or UI.
- The frontend cannot name a program or transaction.
- The query returns only the declared output fields; undeclared fields from M3
  are dropped before serialization.
- No row values are logged, persisted, exported, or included in evidence.
- Live reads are tenant/company scoped. A project binding that does not match
  the loaded `.ionapi` is rejected before any request.
- The query header shows the authenticated identity M3 records for the read.

## Verification

- `cargo test`: **134 passed** (20 new lookup tests).
- `python -m pytest`: **128 passed**.
- `npm run check`: 0 errors, 0 warnings.
- `npm run build`: passes.
- Fixtures:
  - `tests/fixtures/reads/crs610_get.json`
  - `tests/fixtures/reads/crs610_not_found.json`
  - `tests/fixtures/reads/crs610_lst_page1.json`
  - `tests/fixtures/reads/crs610_lst_page2.json`
  - `tests/fixtures/reads/crs620_get.json`
  - `tests/fixtures/reads/mms200_basic_get.json`
  - `tests/fixtures/reads/mms200_fac_get.json`
  - `tests/fixtures/reads/mms200_whs_get.json`
  - `tests/fixtures/reads/pds001_get.json`
- The fixtures deliberately include an undeclared `SECRET` column and a repeated
  boundary row; tests assert both are handled.

## Live checklist

The following cannot be completed until the tenant grants read access:

1. **CRS610** — query a known customer by number; confirm one row and no write
   call.
2. **CRS620** — confirm `CRS620MI/GetBasicData` in MRS002, then query a known
   supplier.
3. **MMS200** — query a known item, facility record, and warehouse record.
4. **PDS001** — confirm `PDS001MI/Get` in MRS002, then query a known product
   structure header.
5. **List** — page through customers and items; confirm the next-page key does
   not repeat or skip a row.
6. **Denial** — query with a user who lacks the transaction; confirm the error
   names the program/transaction and does not leak row data.
7. **Post-EVS100** — query one loaded record after the manual import and review
   the result in EVS110/MNS320/CRS420.
8. **Log/artifact scan** — confirm no key values or result rows appear in
   `connection-diagnostics.log`, the project folder, or evidence.

## Installer

Rebuilt and smoke-tested after the change:

- Artifact: `src-tauri/target/release/bundle/nsis/M3 Migration Workbench_0.1.0_x64-setup.exe`
- Size: 69,920,298 bytes (66.68 MiB)
- SHA-256: `BFD3F92AAFE91B6530427A7BE0EC87994DC98CBDB2944412C39E681E170E757B`
- `scripts/smoke-installed.ps1` passed: silent install, installed sidecar
  ping/read/apply/export, installed app window ready, silent uninstall.
