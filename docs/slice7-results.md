# Slice 7 — read-only M3 record lookup

**Status:** locally implemented, packaged, and live-verified for every declared
read on the six curated targets. The log/artifact scan passed on 2026-12-01; the
remaining checks are the permission-denial case and the post-EVS100 spot check.
See **Live verification** and **Live checklist** below.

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
  - company/division context from the project binding or the connection
    fallback;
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
| `CRS610` | Customer by number | Get | `CRS610MI/GetBasicData` | Live-verified 2026-11-30 |
| `CRS610` | Customers from number | Lst | `CRS610MI/LstByNumber` | Live-verified 2026-11-30, paged |
| `CRS620` | Supplier by number | Get | `CRS620MI/GetBasicData` | Live-verified 2026-11-30 |
| `MMS200_Basic` | Item by number | Get | `MMS200MI/GetItmBasic` | Live-verified 2026-11-30 |
| `MMS200_Basic` | Items from number | Lst | `MMS200MI/LstItmByItm` | Live-verified 2026-11-30, paged |
| `MMS200_Fac` | Item facility record | Get | `MMS200MI/GetItmFac` | Live-verified 2026-11-30 |
| `MMS200_Whs` | Item warehouse record | Get | `MMS200MI/GetItmWhsBasic` | Live-verified 2026-11-30 |
| `PDS001_Header` | Product structure header | Get | `PDS001MI/Get` | Live-verified 2026-11-30 (requires `STRT`) |
| `PDS001_Header` | Product structures from number | Lst | `PDS001MI/List` | Live-verified 2026-11-30 |

All declared reads for the six curated targets have been exercised live on the
test tenant. Tenant authorization is still checked at run time, and no read
result is cached.

## Read contract rules

Each declaration is validated when the catalogue is loaded:

- the program must equal the target's own `mi_program`;
- the transaction must be a `Get*`, `Lst*`, or `List` read (or exactly
  `Get`/`Lst`/`List`); `Add`, `Change`, `Delete`, and arbitrary names are
  rejected;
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

- `cargo test`: **136 passed** (22 new lookup tests).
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

## Live verification

The live checks ran as `MATBRO25`, company `750`, division `AAA`. The
CRS610/MMS200 checks used the project binding; the PDS001 Get used the
connection fallback (no project binding), which the query header showed as
**Scope connection**. No write call was made.

### `CRS610MI/LstByNumber` — 2026-11-30 20:45:34

| Item | Observed |
|---|---|
| Target / read | `CRS610` / Customers from number |
| Criteria | `CUNO = 1` |
| Page | 1 |
| Row count | 50 |
| Result | First page returned 50 rows |

### `CRS610MI/LstByNumber` — page 2, 2026-11-30 20:52:35

| Item | Observed |
|---|---|
| Target / read | `CRS610` / Customers from number |
| Criteria | `CUNO = 1` |
| Page | 2 |
| Row count | 50 |
| Result | Next page returned the continuation page; operator confirmed pagination |

### `CRS610MI/GetBasicData` and `CRS620MI/GetBasicData`

The operator confirmed both singular Gets return records on the same tenant,
company, and division. Exact query metadata was not captured for these two
checks.

### `MMS200MI/GetItmBasic` — 2026-11-30 20:47:47

| Item | Observed |
|---|---|
| Target / read | `MMS200_Basic` / Item by number |
| Criteria | `ITNO = 0-002-162-04` |
| Page | 1 |
| Row count | 1 |
| Result | One row with the declared item fields |

### `MMS200MI/GetItmFac`

The operator confirmed the MMS200 facility read works on the same tenant and
item. No separate query metadata was captured for this check.

### `MMS200MI/GetItmWhsBasic` — 2026-11-30 20:49:51

| Item | Observed |
|---|---|
| Target / read | `MMS200_Whs` / Item warehouse record |
| Criteria | `FACI = A01`, `WHLO = 001`, `ITNO = 0-002-162-04` |
| Page | 1 |
| Row count | 1 |
| Result | One row with the declared warehouse fields |

### `MMS200MI/LstItmByItm` — 2026-11-30

| Item | Observed |
|---|---|
| Target / read | `MMS200_Basic` / Items from number |
| Criteria | `ITNO = AKJPRD001` |
| Page | 1 and 2 |
| Row count | 50 per page |
| Result | List and continuation page returned; paging works |

The first attempt used `LstItmBasic` and returned HTTP 400. A direct M3 API test
confirmed the correct transaction is **`LstItmByItm`**; the template now uses it
and the live list works.

### `PDS001MI/List` — 2026-11-30

| Item | Observed |
|---|---|
| Target / read | `PDS001` / Product structures from number |
| Criteria | Facility-based list |
| Result | Operator confirmed structure rows are returned |

### `PDS001MI/Get` — 2026-11-30 21:32:40

| Item | Observed |
|---|---|
| Target / read | `PDS001` / Product structure header |
| Criteria | `FACI = A01`, `PRNO = AKJPRD001`, `STRT = KIT` |
| Scope | Connection (no project binding) |
| Authenticated as | `MATBRO25` |
| Page | 1 |
| Row count | 1 |
| Result | One row with the declared structure fields |

The Infor page marks `STRT` optional, but this tenant requires it. The
declaration now requires `FACI`, `PRNO`, and `STRT` and the live Get returns the
singular structure.

The screenshots and these records contain only query metadata. Row values are
not kept in the project, log, or this document.

## Live checklist

The following remain to be completed:

1. **Denial** — query with a user who lacks the transaction; confirm the error
   names the program/transaction and does not leak row data.
2. **Post-EVS100** — query one loaded record after the manual import and review
   the result in EVS110/MNS320/CRS420.
3. **Log/artifact scan — passed 2026-12-01.**
   - `connection-diagnostics.log` contains one `.ionapi` load error and no
     query keys or row values.
   - The two most recent project folders (`m3-slice6-ui` and `AB_Agri`) contain
     no lookup criteria or lookup results; evidence holds only workflow
     artifacts.
   - `lookup.rs` only reads the target template and has no write path; the
     frontend does not persist lookup state.

Re-run the scan after the denial and post-EVS100 checks.

## Installer

Rebuilt and smoke-tested after the change:

- Artifact: `src-tauri/target/release/bundle/nsis/M3 Migration Workbench_0.1.0_x64-setup.exe`
- Size: 69,919,695 bytes (66.68 MiB)
- SHA-256: `7DC89F20E84E4B930025858823F610E4D71DD9097F1690190C277E7D4464AAC5`
- `scripts/smoke-installed.ps1` passed: silent install, installed sidecar
  ping/read/apply/export, installed app window ready, silent uninstall.
