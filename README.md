# M3 Data Cleanser

> The repository and the legacy Python application retain the **M3 Data Cleanser** name. The Tauri product direction is the **M3 Migration Workbench**; the current delivery plan is the vertical-slice plan in `BUILD_PLAN.md`.

This repository contains the existing Python desktop application and the Tauri 2 migration prototype.

## Existing Python application

Legacy CSV/Excel → M3 MI-ready CSV + ERRORS Excel. Targets MMS200MI, CRS610MI (customer and address), CRS620MI (supplier and address), and PDS001MI.

### Run

```powershell
pip install -r requirements.txt
python -m app.main
```

Flow: Open CSV/Excel → pick template → Validate → Export. For a multi-file load, Validate then **Add to migration** for each target, then **Check migration** (per-target checks + parent/child orphans) and **Export migration**.

Templates in `templates/` use exact MI field names/lengths. Edit `code_tables.json` per tenant (FACI/WHLO/UNMS/CSCD/CUCD + Whs defaults). Each template declares its own `order`, `defaults_key`, and `code_tables`, so defaults are scoped per target: only MMS200 Basic and Whs declare one. CRS/PDS targets get no defaults—a supplier ORTY must come from the source.

Code synonyms live in the same file under `aliases` (canonical value → known spellings). Clean-up translates a value to what it means, validation still requires the tenant value, and its message names the meaning (`USA means US`; `FRANCE means FR; FR not in code_tables`).

- Customer: the Python app only mirrors `YREF` into `ALCU`; CUNO assignment is not implemented. Release 1 uses a per-project CUNO policy (explicit mapping, recorded sequence, or direct legacy number).
- Load order: MMS200 Basic → Fac → Whs, then CRS610/620, then PDS001, then the customer and supplier address targets (the `order` field in each template)
- Cross-target checks: `app/core/migration.py`; each template declares its `cross_checks` as `{parent, parent_keys, child_keys}`

### Python development checks

```powershell
pip install -r requirements-dev.txt
python -m pytest
```

`app/core/issues.py` is the single record shape for validation errors, recipe changes, and orphan checks; see `GLOSSARY.md` for the vocabulary. The ERRORS sheet is its legacy projection (row, field, issue, value, stage, severity, target), and `row` is the source row of the loaded file, so it survives dedupes.

`app/core/session.py` owns the four-step flow and migration set; the window just draws its state. `app/core/targets.py` is the target catalogue: template metadata plus tenant codes, composed once and cached for the session (`TARGETS.reload()` after editing templates).

Settings live in `.settings.json` (gitignored, local only). Environment variables of the same names override it for one run; the app never writes them.

---

## M3 Migration Workbench (Tauri 2)

The Tauri workbench currently implements the project shell, source intake, cleansing plans, mapping and validation, the migration set, and the tenant connection with scoped MI metadata snapshots over the proven Rust-domain + narrow Python-adapter seam:

```text
Svelte frontend
  → Tauri command
  → Rust-owned source reference, profile, plan, and conversion tables
  → Python pandas adapter (CSV / XLSX / recipes)
  → canonical Parquet with src_row
  → cleaned Parquet + issues Parquet + column trace
  → Rust/Polars paged preview and profile findings
```

It proves the cross-language seam and Windows packaging path. It is not yet the full M3 cleansing application. The vertical-slice plan is in `BUILD_PLAN.md`; Slice 1–7 results are in `docs/slice1-results.md`, `docs/slice2-results.md`, `docs/slice3-results.md`, `docs/slice4-results.md`, `docs/slice5-results.md`, `docs/slice6-results.md`, and `docs/slice7-results.md`, and packaging history is in `docs/packaging-results.md`.

The window starts maximized. Source, Plan, Map & validate, and Approve & upload open as full-page workspace tabs with their own scroll areas, not floating dialogs or an app-wide zoom. Text uses a fixed readable scale with a 12 px (9 pt) floor. See `docs/ui-polish-results.md`.

### Prerequisites

- Windows 10/11 x64
- Node.js LTS
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools with **Desktop development with C++**
- Python 3.11+ with `python_adapter/requirements.txt`

### Run the vertical slice

```powershell
python -m pip install -r python_adapter/requirements.txt
npm install
npm run slice
```

`npm run slice` builds the Python sidecar with PyInstaller, names it for the Rust target triple, and starts Tauri.

The workbench shell is the landing page: create or open a project, add the curated targets, and reopen recent projects. Each target card can take one CSV, XLSX, or XLSM source. The source file stays where it is; the project stores its path, SHA-256, size, and row/column counts. A canonical Parquet table is cached by hash, and the source panel shows initial findings, per-column profiles, and a paged raw preview.

Changing or moving a source marks the target stale and blocks the cached profile until the source is relinked. Slice 1 and Slice 2 evidence is in `docs/slice1-results.md` and `docs/slice2-results.md`.

Each target also has an **Open plan** view:

- ordered, enable/disable, reorder, and remove plan steps;
- all eight legacy recipes plus `truncate`, `pattern`, `fill`, and conversion-table `lookup`;
- a step inspector with per-step changed/removed/skipped counts;
- raw → each applied step → final column trace, paged by `src_row`;
- cleaned-table preview, conversion-table browser, curated and project-scoped tables, CSV import, project-table editing, and CSYTAB sync through `CRS175MI/LstGeneralCode`;
- source coverage, unmapped values, and over-length target values flagged as **Blocks approval**.

Plans are saved under `<project>/plans/<target-run-id>.json`. Applying a plan writes cleaned Parquet, issues Parquet, and a column trace into the app cache, keyed by source hash, plan version, and conversion tables. The approval gate itself arrives in Slice 8; Slice 3 already surfaces the blocking over-length condition.

Each linked target also has **Map & validate**:

- target contract fields with length, required/key flags, defaults, and code tables;
- auto-suggested mapping plus manual source-column or static-value selection;
- project company and per-run division, with blocking `missing_context` issues when absent;
- customer identity policy: explicit CUNO mapping, direct legacy number, or a persisted sequence;
- validation issues tied to `src_row`, including required blanks, lengths, key spaces/duplicates, code tables, email, and source-column gaps;
- code validation also accepts target values from the project conversion tables; M3-synced tables can be rebuilt from CSYTAB, individually or from Settings;
- **Blocks approval** state when any error exists, while review export remains available;
- `M3_READY_*.csv`, `ERRORS_*.xlsx` with ERRORS and Audit sheets, plus MAPPING/PLAN snapshots.

The **Reference** surface shows the resolved MI target contract read-only. When a bound project has a cached MI snapshot it shows the live input fields, snapshot age/quality, advisory template drift, and MI-provided table lineage; otherwise it falls back to the curated template. The mapping field inspector links directly to the relevant contract field.

**Reference → M3 records** is a target-scoped, read-only existence check. Choose a target and one of its declared `Get`/`Lst` reads, enter the key or filter, and page through results of up to 100 rows. The query header shows tenant/company/division, program/transaction, the authenticated identity, timestamp, page, and row count. Only declared reads can run; there is no Add/Change path, and results are session-only. Every declared read on the six curated targets is live-verified, including both lists and pagination; the remaining Slice 7 checks are denial, post-EVS100, and the log/artifact scan. See `docs/slice7-results.md`.

The project page also shows the **migration set**: the target runs in declared load order, their declared dependencies, validation health, and the latest cross-check result. Contract `cross_checks` are executed against the validated outputs, with keys trimmed and uppercased before comparison, so:

- a child key that has no parent row is an `orphan` error tied to `src_row`;
- a blank child or parent key is a `missing_key` warning;
- a declared parent that is not in the project is a `missing_parent` warning;
- a member with no source, a changed/missing source, no validation, stale validation, or blocking validation keeps the check `pending`.

Cross-check results are saved in `<project>/migration/set.json` with a fingerprint of every member (source hash and file state, plan/mapping version, contract hash, validation timestamp, division, and project company). Any change makes the canvas show **Inputs changed** until the checks are re-run. Removing a target is explicit and also removes its plan, mapping, validation output, and cached set. The approval gate itself arrives in Slice 8.

The development connection/metadata/sample-inspection page is at `/prototype/connection` while `npm run tauri dev` is running. The sample intentionally contains a duplicate key, a blank key, and an overlong description so the Rust validation path is visible.

### Release tenant connection and MI metadata

**Settings** is the release-1 connection surface:

1. Choose the administrator-provided `.ionapi`: a backend-service credential or an interactive SSO registration.
2. Connect/test, or sign in and test, with the account's company, division, and language.
3. Bind the project to the loaded host/tenant/company and metadata language.
4. Refresh MI input metadata for the project targets.
5. Keep the snapshot for offline preparation or clear the scoped cache explicitly.

The client secret and optional service-account keys stay in the `.ionapi` file and Rust memory. Only the file path and non-secret tenant/client metadata are remembered in the app-local data directory. Access tokens are memory-only; no refresh token is written. Interactive SSO uses an ephemeral WebView2 profile that is removed when the sign-in window closes. The app supports client-credentials files, backend-service files with `saak`/`sask`, and interactive authorization-code registrations. Interactive files must use a loopback redirect (`http://localhost:8080` or `127.0.0.1`); files with a remote redirect or custom scheme are rejected and the reason is shown at the top of Settings.

MI input metadata from `MRS001MI/LstAdtFieldInf` (`TRTP=I`) is authoritative for mapping and validation. Snapshots are immutable and scoped by ION host, tenant, company, division, language, program, transaction, and direction; the content hash in `validation/summary.json` identifies the exact snapshot used. Live `LENG`, `MAND`, `TYPE`, and `FLDP` override the template; template drift and MI `FILE`/`LNTH` lineage are advisory. Clearing the cache falls back to the template and makes prior validation stale. MDP browsing remains development-only and never overrides MI input rules.

A real tenant refresh can use either a backend-service `.ionapi` or an interactive SSO `.ionapi`. Interactive SSO is now a release option; live CRS610 and MMS200 snapshots were captured with the signed-in user, and the session survives navigation between Project, Reference, and Settings. See `docs/slice6-results.md`.

The app is tenant-neutral: the ION host and tenant come from the loaded `.ionapi`, the company from the project binding, and the division from each target run. Tenant names in `docs/` are live-verification evidence, not app defaults or compiled configuration.

### Release EVS100 generation and approval

After validation, open the target's **Approve** action:

1. **Generate EVS100 CSV** writes a deterministic file named
   `M3MW-<target>-<MIProgram>.<Transaction>.csv` with only the prepared MI
   fields, no `src_row`, and `yyyymmdd` dates.
2. Review the generation record: rows, size, SHA-256, metadata snapshot, and any
   blockers.
3. **Approve this run** binds the exact source, plan, mapping, contract,
   validation, and file hashes. Template-only metadata, blocking issues, stale
   validation, a changed source file, or a changed generated file block approval.
4. **Export evidence** copies the CSV, `evidence.json`, and the validation
   summary/issues.

Approval is per target run and is invalidated by any input change. EVS100 still
performs the M3 import; the app never writes M3 business data.

### Upload, EVS100 handoff, and cleanup

After approval, the same panel shows the upload path:

1. **Upload to FileImport** sends the exact approved CSV with `POST` to the M3
   BE Files API. The remote name adds a short run token, for example
   `M3MW-MMS200-Basic-984434-MMS200MI.AddItmBasic.csv`.
2. The app verifies the upload with a list call and records `upload.json`:
   tenant, company, division, target, local and remote names, SHA-256, size,
   rows, HTTP status, list metadata, approver, operator, `authenticated_as`,
   `execution_identity`, trigger mode, and timestamps.
3. `409` means the remote file already exists. Nothing is overwritten. Replace
   requires an explicit confirmation; cleanup is separate and also requires the
   exact remote file name.
4. **EVS100 option 20** is the manual handoff. Select the listed `FileImport`
   file, run the import, and review EVS110 plus the target program (MNS320,
   CRS420). The app never claims row-level success.
5. **Delete remote file** is explicit. It deletes, verifies with a list call, and
   records `cleanup.json`. Closing or forgetting the project never deletes the
   remote file.

The upload is attributed to the authenticated ION API identity. Interactive SSO
uses the signed-in consultant; a backend-service credential uses its dedicated
integration user. The UI shows the identity M3 will record before uploading.

### Legacy ION API SSO prototype

Development builds also include the original interactive SSO prototype at `/prototype/connection` (linked from Settings only in development):

```powershell
npm run prototype:connection
```

1. Choose an administrator-provided `.ionapi` Authorized App file.
2. Click **Connect with ION API** and finish SSO.
3. Click **Test ION API connection**.

This prototype reuses a dedicated WebView2 profile and is kept as a development tool. The release path is **Settings → interactive sign-in**, which uses an ephemeral profile removed when the window closes and keeps the bearer token memory-only. In both paths the client secret is not stored in app state, logged, or sent to the frontend, and `.ionapi` files are gitignored.

Verified against DEV tenant `ICSGDENA002_DEV`; see `docs/ionapi-connection-results.md`. The prototype is compiled only in development builds.

> Release 1 supports both backend-service credentials and interactive SSO. Interactive SSO uses no persistent profile; see `BUILD_PLAN.md` Slice 6.

### Development metadata browser

After connecting with ION API in the prototype, the development app can load two metadata layers. This browser is not the release metadata path; the release path is Settings + Reference described above.

- MI transaction metadata comes from `MRS001MI/LstAdtFieldInf` and includes field name, type, length, and description.
- The program catalog uses MDP `les/getPrograms`, retaining only Category `API` and Component `MVX` programs.
- Program and table catalogs are stored persistently per tenant and metadata version, so cached metadata remains available offline.
- Known transactions are listed for supported programs; custom transaction entry covers other valid MI pairs.
- M3 table metadata uses the MDP endpoints `analytics/getMetadataVersion`, `analytics/getTables`, and `analytics/getTableColumns`.
- Only tables with Category `MF` and Component `MVX` are retained.
- The filtered table catalog is cached persistently by tenant and metadata version.
- Table columns are loaded from `les/getColumnsUsedByTable/{table}/MVX`, preserving their natural order, and cached per table.
- Cached tables and previously opened columns work offline; a network connection and ION token are required only for uncached data or an explicit refresh.

MI transaction metadata is the contract for validating mapping lengths, required fields, and unknown target fields. Table metadata provides physical table and column context such as `OCUSMA`.

> Release 1 scopes metadata caches to tenant/company and, where metadata varies, division/language. The current prototype's tenant-only path is a development limitation; see `BUILD_PLAN.md` Slice 6.

> The workbench shell uses **Project / Reference / Settings**. Release tenant connection and scoped MI snapshots are in Settings/Reference; the development browser remains under `/prototype/connection`. Read-only M3 record lookup is available in Reference → M3 records; `CRS610MI/LstByNumber` and the MMS200 Basic/Facility/Warehouse Get reads are live-verified, and the remaining reads still need authorization.

### What the slice proved

- Python reads CSV and XLSX as text and writes canonical Parquet with an explicit `src_row` column.
- Duplicate headers, reserved `src_row`, CP1252, accents, leading zeros, and empty rows are preserved or disambiguated without renumbering.
- Rust/Polars reads that Parquet, profiles the raw values, and returns only paged previews.
- The sidecar is a persistent supervised worker: pandas import cost is paid once.
- Measured on the prototype machine: a 10,000-row source linked, profiled, and returned its first page in about 183 ms with the sidecar warm. Cold PyInstaller one-file startup was about 5.5 seconds in the earlier prototype.
- A 10,000-row plan with two actions and a column trace applied in about 2.9 seconds; only the cleaned page and trace page cross the webview.
- The 4-row item fixture produced five blocking validation issues and a review export; the customer fixture produced deterministic direct and sequenced CUNO/YREF/ALCU values.
- A four-target MMS200 Basic → Facility → Warehouse and PDS001 project produced three cross-checks: the orphan `PRNO=A999` was reported as an error on `src_row` 1, revalidating the repaired source marked the stored checks stale, and the UI re-ran all three as passed.
- The source sidecar is 60.64 MiB, includes `openpyxl`, the pandas recipes, and the ERRORS/Audit workbook writer, and contains no PySide/PyQt/Qt modules.

### Tauri checks and packaging

```powershell
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

```powershell
npm run sidecar
npm run tauri build
npm run bundle:inspect
```

`bundle:inspect` writes `.build/bundle-report.json` with installer, executable, and sidecar sizes plus SHA-256 hashes.

For a clean-VM install/launch/uninstall smoke test:

```powershell
npm run bundle:smoke -- -InstallerPath ".\src-tauri\target\release\bundle\nsis\M3 Migration Workbench_0.1.0_x64-setup.exe"
```

Release 1 packaging decisions: Windows 10/11 x64, NSIS per-user installation, WebView2 `downloadBootstrapper`, Python sidecar through `externalBin`, and no auto-updater.
