# M3 Migration Workbench — Release 1 Build Plan

- **Status:** implementation plan derived from the [Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1).
- **Supersedes:** the phase-oriented Tauri port plan. The old plan is historical context, not the current sequence.
- **Target:** Windows 10/11 x64, release 1.
- **Delivery:** Tauri 2 + Svelte 5, Rust-owned domain and state, persistent Python/pandas sidecar.
- **Release bar:** one consultant completes one real pilot target through approved upload without developer or Excel workarounds. The product supports the curated MMS200 / CRS610 / CRS620 / PDS001 set, plus customer and supplier address targets, and up to 10,000 rows per target.

---

## 1. What release 1 is

Release 1 is a **governed migration-preparation and handoff tool**:

```text
Create/open project
  → add one source per target (path + hash)
  → profile the raw source
  → build a cleansing plan
  → map to MI input fields
  → validate against a metadata snapshot
  → generate EVS100-compatible CSV
  → approve the target run
  → upload to MvxFileTransfer/FileImport
  → hand off to EVS100 option 20
```

The app never writes business data through Add/Change MI. EVS100 performs the write. Approval is per target run; any input change invalidates it. Manual EVS100 option 20 is the guaranteed handoff; API-triggered `EVS100MI/ImportFile` is a tenant-piloted capability, not a release-1 guarantee.

The Reference section also offers target-scoped, read-only `Lst`/`Get` lookup for pre-load existence checks and post-EVS100 spot checks. It is not automated reconciliation and never issues Add/Change calls.

**Release-1 non-goals:** direct Add/Change MI writes, automated result reconciliation, retry workbooks, AI/Copilot, on-prem M3, arbitrary MI configuration, macOS/Linux/ARM64, auto-update, XLSX upload (CSV per target only), and remote file auto-deletion.

---

## 2. Starting point

Already proven and reusable:

- Svelte → Tauri/Rust → persistent Python sidecar → canonical Parquet with `src_row` → Polars validation → paginated preview.
- Local NSIS per-user install, installed sample load, and uninstall. Clean-VM and WebView2-absent tests remain.
- ION API interactive SSO and `MNS150MI/GetUserData`; MI/MDP metadata discovery and tenant-scoped offline caches.
- Legacy Python application (`app/`, `tests/`) with 104 passing tests as the parity oracle and fixture source. The Python sidecar adapter (`python_adapter/`) remains part of the product; only the legacy UI/app is retired.
- Throwaway cleansing-plan mockup on `prototype/cleansing-plan`: pipeline + column trace, conversion-table drawer, migration-set canvas.

What must change or retire:

- The hard-coded sample inspection is not the product validator.
- The current page is a connection/metadata prototype, not the workbench shell.
- Interactive SSO is a release option with an ephemeral browser profile; backend-service credentials remain supported.
- AI, theme, plaintext settings, MAP/RECIPE sidecars, and the cloud browser-session spike are not release-1 parity.
- The current metadata cache is tenant-only; the project model needs tenant + company (+ division/language where metadata varies).

---

## 3. Architecture and ownership

| Owner | Owns |
|---|---|
| `Project` | Project manifest, target runs, source references/hashes, evidence links, tenant/company binding, divisions. |
| `Session` | Active target run: raw table, cleaning plan, mapping, validation, generation, approval state. |
| `Targets` | Curated target catalogue, field contracts, load order, defaults, cross-check declarations. |
| `Codes` | Alias vocabulary, tenant code tables, column-to-domain map. |
| `Issues` | One issue record shape: findings, recipe notes, validation, cross-checks, audit projection. |
| `CleansingPlan` | Ordered actions, enable/disable, parameters, column trace, plan version. |
| `ConversionTables` | Reference source, aliases, project overrides, coverage, fallback, target-length checks. |
| `MigrationSet` | Target-run members, load order, dependencies, cross-checks, staleness. |
| `Tenant` / `Metadata` | Backend-service or interactive SSO auth, tenant/company/division, metadata snapshots, caches. |
| `Approval` / `Upload` | Approval record, generated file, upload/cleanup receipts, execution identity. |
| Python adapter | CSV/XLSX reading, pandas recipe execution, Excel writing. Nothing else. |

**Data rules**

- Every canonical table has `src_row: Int64` first. It is assigned once from the original source data row, survives cleaning, mapping, validation, and export, and is never written to the EVS100 CSV.
- Large tables move through Parquet. The frontend receives previews and pages, never a whole table.
- The plan is saved in the project; approved evidence includes source hash, cleaned snapshot, plan/mapping, metadata snapshot, validation report, generated CSV, approval, upload receipt, and cleanup receipt.
- MI input metadata is authoritative. MDP table metadata is advisory. Fixture metadata snapshots are test-only and can never approve/upload.
- A project binds to one tenant and company; divisions vary per target run and are recorded with the run.

### Surface map

| Surface | Purpose |
|---|---|
| **Project** | The migration workflow: source → cleanse (pipeline + column trace) → map → validate → migration set → approve/upload. |
| **Reference** | Read-only exploration: MI input contracts and target-scoped M3 record lookup. Conversion tables are managed inside the Plan workspace, under Tables. |
| **Settings** | App and tenant configuration: tenant connection, company/division defaults, metadata-cache management, recent projects, diagnostics and support bundle. |

The project header shows tenant/company and connection status; each target run shows its division. The connection is not part of the project workflow, and the metadata browser is not inside Settings.

---

## 4. Test strategy

Every slice must end with all relevant checks green. A milestone is not complete if it only works in a development build.

**Automated layers**

1. **Rust unit tests** — project, targets, codes, issues, plan, validation, migration set, approvals, tenant binding.
2. **Rust integration tests** — temp Parquet/project round-trips, load → clean → map → validate → generate → approve → upload-mock.
3. **Python adapter tests** — protocol framing, CSV/XLSX read, all recipe operations, `src_row`, Excel writing.
4. **Golden contract tests** — shared fixtures compare Python and Tauri outputs: cleaned table, issues, generated CSV, ERRORS/Audit rows.
5. **Frontend checks** — `npm run check`, `npm run build`; add Vitest only for pure state logic that is hard to prove in Rust.
6. **Tenant smoke tests** - non-production company/division, backend-service or interactive SSO credential, metadata refresh, upload/list/cleanup.
7. **Installer tests** — clean Windows 10/11 VM, WebView2 present/absent, Unicode/long paths, uninstall/reinstall.
8. **Security tests** - no secret/token/row data in logs, no persistent SSO profile, tenant isolation, no remote auto-delete.

**Golden fixture layout**

```text
tests/fixtures/golden/<name>/
  source.csv
  source.xlsx
  expected_profile.json
  expected_plan.json
  expected_issues.json
  expected_export.csv
  expected_errors.xlsx
  expected_audit.json
```

**Commands**

```powershell
python -m pytest
npm.cmd run check
npm.cmd run build
cargo test --manifest-path src-tauri/Cargo.toml
```

Packaging and pilot checks:

```powershell
npm.cmd run sidecar
npm.cmd run tauri build
npm.cmd run bundle:inspect
npm.cmd run bundle:smoke -- -InstallerPath .\src-tauri\target\release\bundle\nsis\M3DataCleanser-setup.exe
```

If the Tauri dev app holds the Cargo target lock:

```powershell
$env:CARGO_TARGET_DIR = ".build/cargo-test"
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## 5. Delivery slices

Each slice is end-to-end: domain, persistence, UI, and tests. Slices can be developed in parallel only where their dependencies are already green.

| # | Slice | User-visible outcome | Exit gate |
|---:|---|---|---|
| 1 | Workbench shell and project | Create, save, reopen a project and see the curated targets | Project round-trip; target catalogue; release build |
| 2 | Source intake and profile | Add CSV/XLSX, see initial findings and paged preview | Text/`src_row` fixtures; 10k-row preview |
| 3 | Cleansing plan and tables | Build, save, and preview an ordered plan with conversion tables | Python parity for recipes; coverage/length blocking |
| 4 | Mapping and validation | Map fields, see blocking issues, export ERRORS + Audit | Every issue kind; golden comparison |
| 5 | Migration set | See target pipelines in series with dependencies and cross-checks | Basic→Fac→Whs/PDS001 fixture; stale members |
| 6 | Tenant and live metadata | Connect with a backend service or interactive SSO, refresh metadata, work offline | No secret or persistent SSO profile; tenant isolation |
| 7 | Read-only M3 records | Look up existing or loaded records by target key | Target-scoped, paged, no writes, no persistence |
| 8 | Approval and evidence | Generate EVS100 CSV, approve a run, inspect the evidence chain | Deterministic export; approval invalidation |
| 9 | Upload and handoff | Upload, verify, hand off to EVS100, clean up explicitly | Test-tenant upload/list/cleanup; receipts |
| 10 | Pilot and parity gate | One real pilot target end-to-end | Golden suite, clean VM, pilot sign-off |

**Dependencies:** Slice 1 → 2 → 3 → 4 → 5. Slice 6 can start after Slice 1 and must land before Slice 8. Slice 7 depends on 6 and can run in parallel with 8. Slice 8 depends on 4 and 6; Slice 9 depends on 6 and 8; Slice 10 is the release gate.

---

### Slice 1 — Workbench shell and project lifecycle

**Status:** locally implemented and packaged; see `docs/slice1-results.md`. Clean-VM, WebView2-absent, and signing checks remain in Slice 10.

**Outcome:** A consultant can create a named project, choose a folder, save it, reopen it offline, and see the curated targets, including customer and supplier addresses. The prototype page is no longer the product shell.

**Build**

- `Project` and `ProjectManifest` in Rust: version, name, folder, tenant/company fields (unbound at first), target runs, source references, evidence folder.
- Bundled target catalogue loaded from `templates/`; stable target IDs and friendly labels.
- Svelte workbench shell with three top-level surfaces: **Project**, **Reference**, and **Settings**. The tenant connection lives in Settings; the metadata browser lives in Reference.
- Project home, target list, project status, save/reopen, recent projects.
- Tauri commands for project create/open/save/close and target list. Thin commands; domain in Rust.
- Evidence folder layout under the project folder.
- App settings in app data: recent projects and last folder; no secrets in settings.
- Product identity: the release shell uses **M3 Migration Workbench**; the legacy Python app remains **M3 Data Cleanser**. Update installer/window labels while keeping stable target IDs.
- Remove the hard-coded sample inspection from the release command path; keep it only as a dev sample.

**Testable milestones**

1. **Project round-trip** — create a project, add a target, save, close, reopen; manifest version, name, target list, source refs, and evidence paths match. Pass: Rust integration test + manual reopen offline.
2. **Target catalogue** — the curated targets load in declared order with stable IDs, JSON labels, and parent cross-checks; no network. Pass: Rust test + UI list matches.
3. **Folder safety** — project folders with spaces, Unicode, and long paths work; source files are not copied. Pass: path fixture test + manual check.
4. **Release shell** — the workbench shell is in the release build; the connection/metadata prototype is not the landing page. Pass: `npm run build` + installed app check.
5. **Settings/recent** — recent projects and last folder survive restart; settings contain no secrets. Pass: restart test + file scan.
6. **Navigation surfaces** — Project, Reference, and Settings are distinct; Reference is read-only; Settings holds the tenant connection; the connection is not on the project workflow. Pass: UI check.
7. **Product identity** — installer and window show **M3 Migration Workbench**; legacy Python references remain **M3 Data Cleanser**; target IDs are unchanged. Pass: release build + installer check.
8. **Checks** — `cargo test`, `npm run check`, `npm run build` pass.

**Out of scope:** source loading, cleansing, mapping, tenant connection.

---

### Slice 2 — Source intake and initial profile

**Status:** locally implemented and exercised through the Tauri app; see `docs/slice2-results.md`. Native file-picker click-through and clean-VM checks remain.

**Outcome:** A consultant adds one CSV or XLSX source to a target, sees the initial findings, and pages through the raw data. The source path and hash are pinned.

**Build**

- Adapter `read_table` supports CSV and XLSX (first sheet default; sheet picker only if real workbooks require it).
- Sidecar bundle: remove unused PySide6, add `openpyxl` for XLSX, keep pandas/pyarrow, and record the new sidecar size.
- Text-preserving load: UTF-8/CP1252/Latin-1, comma/semicolon/tab/pipe, leading zeros, accents, duplicate headers, empty rows/columns.
- Raw values are preserved for profiling; the loader does **not** trim before the user sees the data.
- `src_row` assigned from the original data-row position; empty-row gaps preserved, never renumbered.
- `Profile`/`Findings` in Rust: rows, columns, missing, distinct, duplicate candidates, whitespace, case, length, pattern summaries.
- Paginated preview command; no full-table JSON.
- Project source entry: path + SHA-256; relink/stale when the source moves or changes.

**Testable milestones**

1. **CSV fidelity** — CP1252 semicolon file, leading zeros, accents, duplicate headers, and empty rows load with expected values. Pass: golden fixtures.
2. **XLSX fidelity** — first sheet loads as text with dates/decimals preserved; no formula/script execution. Pass: golden XLSX fixture.
3. **`src_row` identity** — empty-row gaps remain; dedupe does not renumber. Pass: source-row fixtures.
4. **Raw findings** — whitespace and case findings are non-zero on deliberately messy data. Pass: profile fixture.
5. **Hash/relink** — changing the source marks the target stale and prompts relink; unchanged source reopens. Pass: project test.
6. **Scale** — a 10,000-row target loads and pages responsively; only preview pages cross the webview. Pass: performance test.
7. **Sidecar hygiene** — the sidecar starts with only adapter dependencies; PySide6 is absent; openpyxl loads XLSX; the new sidecar size is recorded. Pass: sidecar build + import smoke.

**Out of scope:** cleaning actions, mapping, validation.

---

### Slice 3 — Cleansing plan, conversion tables, and column trace

**Status:** locally implemented and exercised through the Tauri app; see `docs/slice3-results.md`. The approval gate itself lands in Slice 8; over-length conversions are already flagged as blocking.

**Outcome:** A consultant builds an ordered cleansing plan, sees raw → each action → final for a column, saves it with the project, and gets reference-backed conversions with coverage and length checks.

**Build**

- Rust `CleansingPlan`: ordered steps, enable/disable, reorder, parameters, version, notes. One action targets one column; table actions are explicit.
- Adapter `apply_plan`: pandas execution of the eight legacy operations plus `truncate`, `pattern`, and `fill`. `lookup` uses a conversion table.
- Eight legacy operations: `trim`, `change_case`, `find_replace`, `normalize_number`, `normalize_date`, `map_codes`, `fill_defaults`, `drop_duplicates`.
- Pipeline + column trace UI, step inspector, before/after counts, skip-instead-of-crash.
- Conversion tables: `CSYTAB`/`CSYPAR`/dedicated table/MI/curated/custom source kinds; shared tenant reference vs project aliases/custom table; coverage, unmapped policy, target-length blocking.
- Plan save/load in the project; any plan change invalidates validation and approval.
- `templates/code_tables.json` aliases seed the shared curated layer; live tenant values arrive in Slice 6.

**Testable milestones**

1. **Plan round-trip** — add, edit, reorder, disable, remove, save, reopen; plan version and step order match. Pass: Rust test + JSON fixture.
2. **Recipe parity** — all eight legacy operations match Python on shared fixtures, including before/after notes and `src_row`. Pass: golden contract test.
3. **New actions** — truncate, pattern, fill, and lookup behave deterministically; bad steps become `skipped` issues, not crashes.
4. **Column trace** — raw → each enabled action → final is correct for the selected column; changed counts match the table. Pass: trace fixture.
5. **Reference coverage** — a conversion table shows mapped/unmapped values; a target-length overflow blocks approval; shared/project scope is visible. Pass: supplier-group and payment-term fixtures.
6. **Scale** — applying the plan to 10,000 rows stays within the target; only previews cross the webview.

**Out of scope:** mapping to target fields, validation, migration set.

---

### Slice 4 — Mapping and validation

**Status:** locally implemented and exercised through the Tauri app; see `docs/slice4-results.md`. The approval gate and warning acknowledgement land in Slice 8; this slice reports blocking and allows review export.

**Outcome:** A consultant maps source columns to MI input fields, sees blocking issues tied to `src_row`, and exports the familiar ERRORS workbook plus an Audit sheet.

**Build**

- Target catalogue from `templates/`, plus metadata snapshot fixture for offline development. Fixture snapshots are test-only and cannot approve/upload.
- `Mapping`: suggestion + manual mapping, required-field visibility, only-mapped-columns output, duplicate target mapping rejection, mapping save/load.
- Mapping and validation link into the **Reference** surface, filtered to the relevant target/program/transaction/field; Reference stays read-only.
- MI input metadata contract: field names, lengths, required flags, defaults, code tables.
- Customer identity policy: per-project explicit CUNO mapping (default), recorded sequence, or direct legacy number; `YREF` stores the legacy number and `ALCU` mirrors it; generated sequences are deterministic and retained.
- Company/division context: `CONO`/`DIVI` filled from tenant context; offline runs require an explicit selection; changing context invalidates approval.
- `Issues` port: missing column, mandatory blank, length, bad code, email, duplicate key, key spaces, skipped/changed/deduped, orphan; severity/stage/row/field/target.
- Raw initial findings vs post-plan validation results are visibly distinct.
- ERRORS seven columns (`row, field, issue, value, stage, severity, target`) + Audit sheet with before/after, recipe step, dedupe rows, source hash, plan/metadata snapshots.
- Review export allowed with error-severity issues; approval blocked. Warnings can be acknowledged with evidence.

**Testable milestones**

1. **Target contract** — the curated targets load with expected fields, lengths, required flags, defaults, and code tables; MMS defaults never leak to CRS/PDS. Pass: target fixtures.
2. **Mapping** — auto-suggest never blocks manual correction; missing required fields are visible; duplicate target mappings are rejected; only mapped columns export; contextual Reference links open the correct contract/field. Pass: mapping fixtures + UI check.
3. **Issue kinds** — every issue kind, severity, stage, field, target, and `src_row` matches the golden fixture; duplicate/key-space checks run on real templates. Pass: per-kind tests.
4. **Audit** — recipe changes and dedupe rows survive validation; ERRORS keeps seven columns; Audit carries before/after and snapshots. Pass: golden ERRORS/Audit comparison.
5. **Blocking rule** — error-severity issues block approval/upload; review export remains available; warnings require acknowledgement. Pass: approval-gate test.
6. **Customer identity and company context** — explicit, sequence, and direct CUNO policies produce the expected CUNO/YREF/ALCU values; a recorded sequence does not renumber on re-run; `CONO`/`DIVI` match tenant context or an explicit offline selection; changing either invalidates approval. Pass: identity fixtures + context tests.
7. **Parity** — Python vs Tauri issue and export comparison passes on the shared fixture set.

**Out of scope:** live tenant metadata (Slice 6), record lookup (Slice 7), approval (Slice 8), upload (Slice 9).

---

### Slice 5 — Migration set and cross-target checks

**Status:** locally implemented, packaged, and exercised through the Tauri app; see `docs/slice5-results.md`. Approval remains Slice 8; live metadata and tenant-scoped checks remain Slice 6.

**Outcome:** A consultant prepares multiple targets in one project, sees them as pipelines in series, and knows which dependencies and cross-checks block a target.

**Build**

- `TargetRun`: target, source path/hash, plan/mapping/metadata snapshot, division, status, approval state, generated file.
- `MigrationSet`: add/replace by target, load order, explicit remove/clear, provenance, staleness.
- Cross-check declarations: parent/child keys, composite keys (`FACI+ITNO`), missing-parent warning, missing-key warning, orphan error with `src_row`.
- Migration-set canvas: target pipelines in suggested load order, dependencies, checks, approval gates; open the current target’s pipeline.
- Stale member rules: source/plan/mapping/metadata change marks the member stale; explicit update and re-approval.

**Testable milestones**

1. **Add/replace/order** — Basic → Fac → Whs → CRS610 → CRS620 → PDS001 → customer address → supplier address loads in declared order; replacing a target replaces its member. Pass: migration-set test.
2. **Cross-checks** — Basic→Fac→Whs, PDS001, and the address parent/child relationships pass on valid fixtures; orphan, missing parent, and missing key cases produce the expected issues. Pass: cross-check fixtures.
3. **Composite keys** — `FACI+ITNO` and `ITNO → PRNO` work with source-row traceability.
4. **Staleness** — changing the source or plan marks the member stale; reopening a new source preserves the set; re-add and re-approve are explicit.
5. **Scope** — members from different tenants/companies cannot mix; divisions are recorded and displayed; incompatible scopes block checks.
6. **Canvas** — the target chain, dependencies, cross-check status, and approval gate are understandable without logs; the current target opens its pipeline.

**Out of scope:** live EVS100 execution, reconciliation, retries.

---

### Slice 6 — Tenant connection and live metadata

**Outcome:** A consultant connects with an administrator-provided backend-service `.ionapi` or an interactive SSO `.ionapi`, sees tenant/company/division context, refreshes MI input metadata, and can prepare offline from a cached snapshot.

**Status:** locally implemented, packaged, and verified live through interactive SSO; see `docs/slice6-results.md`. CRS610 and MMS200 returned live MI input snapshots, and the session survived navigation between workbench pages. Backend-service credentials remain supported but still need a live comparison. MDP browsing remains advisory/development-only; MI input metadata is authoritative. Approval and upload gates remain Slice 8/9.

**Build**

- Backend-service or interactive SSO Authorized App; `.ionapi` path and non-secret metadata; client secret and service-account keys stay in the file.
- Client-credentials, service-account password, or interactive SSO token in memory; no refresh token on disk; no persistent SSO profile.
- Tenant connection UI in **Settings**; metadata browsing in **Reference**; cache/snapshot controls in Settings.
- Tenant/company binding; division per target run; rebind/switch rules; approval invalidation.
- MI input metadata from `MRS001MI/LstAdtFieldInf`; MDP program/table metadata advisory.
- Metadata snapshots: host, tenant, company, division, language, version, content hash; refresh on connect + manual; age/version visible.
- Caches scoped to tenant/company/division/language; offline use; explicit clear; no cross-tenant reuse.
- Release interactive SSO in Settings with an ephemeral WebView2 profile and memory-only token; keep the legacy prototype clearly separated.

**Testable milestones**

1. **Credential safety** — `.ionapi` parse returns no secret to the frontend; logs and errors contain no secret/token; token is memory-only. Pass: Rust tests + log scan.
2. **No persistent SSO** - the release build has no persistent SSO profile; interactive sign-in uses an ephemeral profile that is removed when the window closes. Pass: build/config test + manual check.
3. **Tenant binding** — project tenant/company is fixed; switching requires rebind; rebind clears live metadata and invalidates approvals. Pass: binding tests.
4. **Division scope** — multiple divisions per company work; each run records its division; changing a division invalidates that run. Pass: scope fixtures.
5. **Metadata authority** — MI input metadata drives mapping/validation; fixture snapshots cannot approve; MDP differences are advisory. Pass: metadata-authority tests.
6. **Offline** — after a refresh, restart offline and validate/approve from the cached snapshot; clear the cache and confirm approval is blocked. Pass: offline test.

**Out of scope:** record lookup (Slice 7), approval (Slice 8), upload (Slice 9), EVS100 trigger, reconciliation.

---

### Slice 7 — Read-only M3 record lookup

**Status:** locally implemented and packaged; see `docs/slice7-results.md`.
Every declared read on the six curated targets is live-verified, including both
lists and pagination. The remaining checks are the permission-denial case, the
post-EVS100 spot check, and the log/artifact scan.

**Outcome:** A consultant can answer “does this customer/item already exist?” before load and “is it there?” after EVS100 without leaving the workbench or writing data.

**Build**

- Target metadata declares allowed read transactions: `read_kind` (`Lst`/`Get`), program, transaction, key fields, optional filters, output labels, and page limit.
- **Reference → M3 records**: choose a target, choose an allowed read transaction, enter the declared key or small filter set, and run the query.
- Paged results, 50 rows by default and a hard cap of 100; no full-table pulls; clear timeout and permission errors.
- Query header shows tenant/company/division, program/transaction, timestamp, row count, and page. Row values are never logged.
- Results are session-only: no project persistence, no export by default, no cache.
- The backend service account gets read authorization only for the declared list/get transactions; no Add/Change path is exposed.
- This is a manual spot check, not automated reconciliation and not a retry trigger. Arbitrary program/transaction names are rejected in release 1.

**Testable milestones**

1. **Read contract** — target metadata lists the allowed read transactions; arbitrary program/transaction names are rejected. Pass: contract fixtures.
2. **Key lookup** — searching by the declared key/filter returns paged results with correct empty/error states. Pass: mock MI fixtures + test-tenant query.
3. **No writes** — the UI and service expose no Add/Change path; tests assert no write calls. Pass: security test.
4. **Data handling** — results are session-only; no row data in logs or project artifacts; tenant/company/division are shown. Pass: log/artifact scan.
5. **Spot checks** — a pre-load existence check and a post-EVS100 lookup work for at least CRS610, CRS620, MMS200, and PDS001 fixtures. Pass: test-tenant checklist.
6. **Reference UX** — M3 records sits beside contracts, tables, and conversion tables; pagination, empty, and error states are clear. Pass: UI check.

**Out of scope:** automated reconciliation, result ingestion, retry workbooks, a general MI console, arbitrary queries, editing, full-table exports, and persisted result history.

---

### Slice 8 — Approval, generation, and evidence chain

**Outcome:** A consultant generates an EVS100-compatible CSV for a target, reviews the evidence, approves the exact run, and can see why an approval was invalidated.

**Status:** locally implemented, packaged, and verified live against the test project; see `docs/slice8-results.md`. Upload and EVS100 handoff remain Slice 9.

**Build**

- EVS100 CSV generation: exact MI input fields, `<prefix>-<MIProgram>.<Transaction>.csv`, UTF-8, `yyyymmdd`, `.` decimals, no `src_row`, no app metadata, size/row ceilings.
- Deterministic output and SHA-256; regeneration after any change.
- Approval gate: valid metadata snapshot, no error-severity issues, tenant/company/division match, source/mapping/plan/file hashes match.
- Approval record: approver, timestamp, tenant/company/division, source hash, plan/mapping hash, metadata snapshot, validation report, generated file hash, execution identity/trigger mode reserved.
- Evidence viewer/export; Audit sheet; stale approval state; no secrets in evidence.
- Review export remains possible with errors; approval/upload remain blocked.

**Testable milestones**

1. **EVS100 format** — filename routing, headers, encoding, dates/decimals, and no `src_row` match the contract. Pass: golden CSV comparison.
2. **Determinism** — the same inputs produce the same bytes/hash; a changed input produces a different hash and invalidates approval. Pass: hash fixture.
3. **Approval gate** — missing metadata snapshot, error-severity issue, tenant mismatch, or changed file blocks approval. Pass: gate matrix.
4. **Evidence** — the record contains all required hashes/artifacts and no secrets; Audit shows before/after and dedupe rows. Pass: evidence fixture + log scan.
5. **Stale state** — after any source/plan/mapping/metadata change, the UI shows stale and refuses upload until re-approval.

**Out of scope:** remote upload, EVS100 trigger.

---

### Slice 9 — Upload, handoff, and cleanup

**Outcome:** A consultant uploads the approved CSV to `MvxFileTransfer/FileImport`, verifies it, runs EVS100 option 20, and later removes the remote file explicitly.

**Status:** locally implemented, packaged, and smoke-tested. The live `FileImport` list check returned HTTP 403 for `MATBRO25`; upload and cleanup remain live-pending until `M3BE-FileAdmin` or the file-API entitlement is granted. See `docs/slice9-results.md`.

**Build**

- M3 BE Files API client through ION API: list, upload `POST`, replace `PUT` only on explicit confirmation, delete `DELETE`.
- Unique run-based filename; `409` handling; no silent overwrite; size ceiling and content validation.
- Upload verification with list metadata (name, last modified, size) and local SHA-256.
- Upload receipt: tenant/company/division, target, filename/hash/size, HTTP status, list metadata, `approved_by`, `operator`, `authenticated_as`, `execution_identity`, `trigger_mode`, timestamp.
- Release-1 identity: the receipt records the actual ION API identity that performs the upload. A backend-service credential uses the dedicated integration user; interactive SSO uses the signed-in consultant. The UI shows “M3 will record this as …” before upload. The human who runs EVS100 option 20 is recorded as the operator.
- Manual EVS100 handoff: exact filename, option 20 guidance, EVS110/MNS320/CRS420 review; no claim of row-level success.
- Explicit cleanup after review: delete and verify; cleanup receipt; no remote deletion on `Forget`, project archive, or project delete.
- Optional tenant-piloted `EVS100MI/ImportFile` behind an administrator flag; it requires the same approval, shows the execution identity, and records “request accepted”, not “rows imported”.
- A timed-out trigger is never retried automatically; the user checks the file list and MNS320/EVS110 before retrying.

**Testable milestones**

1. **Upload contract** — `POST` creates a unique file; `409` is surfaced; no automatic `PUT`; size/content limits enforced. Pass: mock tests + test-tenant run.
2. **Verification** — list metadata matches name/size/time; local hash is recorded; a failed upload leaves a clear error and no false receipt.
3. **Handoff** — the UI shows the exact filename, tenant/company/division, and EVS100 option 20 instructions; the app does not claim row success.
4. **No auto-delete** — `Forget`, archive, and project delete leave the remote file; only the explicit cleanup action deletes. Pass: integration test.
5. **Cleanup verification** — delete returns `204`, list no longer shows the file, cleanup receipt is recorded; a failed delete is recorded and the file remains.
6. **Security** — no token/secret/row data in logs; execution identity is visible before upload.
7. **Execution identity** — the receipt records the actual ION API identity for upload (the dedicated integration user for a backend-service credential, or the signed-in consultant for interactive SSO) and the human operator for manual EVS100; future `EVS100MI`/direct MI fields are reserved but inactive; direct MI remains out of scope. Pass: receipt fixture + UI check.

**Out of scope:** automatic reconciliation, retry workbooks, direct MI writes, guaranteed API trigger.

---

### Slice 10 — Pilot hardening and parity gate

**Outcome:** A release candidate can be installed on a clean Windows machine, passes the golden parity suite, and one consultant completes one real pilot target without developer or Excel workarounds.

**Build**

- Golden fixture suite from the Python app; Tauri contract tests.
- Clean-VM installer checks; WebView2 present/absent; Unicode/long paths; uninstall/reinstall.
- 10,000-row performance and memory checks; previews, plan apply, validation, export.
- Security review: no secrets/tokens in logs, no persistent SSO profile, tenant isolation, no remote auto-delete, redacted support bundle.
- User documentation, release notes, known limitations, support-bundle instructions.
- Legacy Python retirement: tag the legacy application/UI (`app/`, `tests/`) as `legacy-python-reference`, remove it from the release artifact, and keep it as a read-only oracle. The Python sidecar adapter (`python_adapter/`) stays bundled and supported.

**Testable milestones**

1. **Golden parity** — all golden fixtures compare Python and Tauri outputs; every issue kind, recipe, target, migration check, export, and Audit row passes.
2. **Installer** — clean Windows 10/11 VM installs, launches, loads a source, validates, generates, approves, uploads to the test tenant, and uninstalls; no Python/Rust/Node required.
3. **Scale** — 10,000 rows per target stay within the performance targets; no full-table JSON; memory remains bounded across repeated loads.
4. **Security** — log/artifact scan finds no secrets, tokens, SSO cookies, or unexpected row data; tenant/company isolation holds; remote files are not auto-deleted.
5. **Pilot** — one consultant completes one real target through approved upload and EVS100 handoff; the evidence chain is complete; no developer or Excel workaround.
6. **Sign-off** — engineering owns the fixture evidence; the pilot consultant confirms self-service; the product owner signs the gate; the legacy Python application is retired as a supported path while the sidecar remains.

---

## 6. Release gate checklist

- [ ] Golden fixture suite passes for the durable migration core.
- [ ] Installer and window show **M3 Migration Workbench**; legacy Python references remain **M3 Data Cleanser**.
- [ ] Project, Reference, and Settings are distinct; the connection lives in Settings, metadata browsing lives in Reference, and contextual links work.
- [ ] Reference record lookup is target-scoped, paged, read-only, and never issues Add/Change calls.
- [ ] All curated targets load, map, validate, generate, and export, including customer and supplier addresses.
- [ ] Customer identity policy (explicit/sequence/direct) and `CONO`/`DIVI` context are covered by fixtures and tenant context.
- [ ] Settings and recent projects survive restart without secrets.
- [ ] MMS200 Basic → Fac → Whs, PDS001, and CRS610/CRS620 address parent checks pass; single-target fixtures pass.
- [ ] Duplicate keys, key spaces, length overflow, code tables, defaults, and duplicate mappings produce the expected issues.
- [ ] ERRORS keeps seven columns; Audit carries before/after, stage, recipe step, dedupe rows, hashes, and snapshots.
- [ ] Backend-service or interactive SSO `.ionapi`; no secret/token on disk or in logs; no persistent SSO profile.
- [ ] Project binds tenant + company; divisions are per run; caches are scoped and clearable.
- [ ] Approval requires a live metadata snapshot and no error-severity issues.
- [ ] EVS100 CSV is deterministic, correctly named, and excludes `src_row`.
- [ ] Upload uses `POST`, verifies with a list call, records a receipt, and never auto-deletes.
- [ ] Explicit cleanup verifies deletion and records a cleanup receipt.
- [ ] Clean Windows 10/11 VM install/launch/load/validate/export/uninstall passes.
- [ ] 10,000 rows per target remains responsive.
- [ ] One real pilot target completes without developer or Excel workarounds.
- [ ] Legacy Python application/UI is tagged `legacy-python-reference` and removed from the release artifact; the Python sidecar adapter remains bundled.
- [ ] Product owner signs off; known limitations and tenant follow-ups are documented.

---

## 7. Cross-cutting requirements

**Performance**

- Cold application startup under 10 seconds on the reference VM.
- Warm 10,000-row source load and profile under 2 seconds after the sidecar is warm.
- Preview pages of 100 rows under 200 ms after the table is loaded.
- Plan apply and validation on 10,000 rows under 2 seconds; progress/cancel for longer work.
- No full-table JSON crossing the webview; bounded memory across repeated loads.

**Security**

- Backend-service or interactive SSO credential; `.ionapi` secret and service-account keys stay in the administrator-controlled file.
- `.ionapi` files are gitignored and never committed; project artifacts contain only non-secret tenant/client metadata.
- Tokens memory-only; interactive SSO uses an ephemeral WebView2 profile removed on window close; no refresh token or persistent SSO profile in project artifacts/logs.
- Tenant/company binding; divisions per run; caches tenant/company scoped; no cross-tenant reuse.
- Project folders use Windows ACLs; recommend BitLocker; warn on network/removable drives. No app-level encryption in release 1; projects stay portable.
- Logs metadata-only; support bundles opt-in, previewed, redacted; no telemetry.
- Upload only generated CSV; `POST`; list verification; no automatic remote deletion.
- Frontend capability grants file dialogs only; no shell or filesystem access.

**Observability**

- Local, rotating diagnostic logs with tenant/company/division, run ID, target, file hash/size, HTTP status, and error codes.
- No row data, request bodies, `.ionapi` contents, tokens, or Authorization headers.
- A user-initiated support bundle can include redacted metadata and selected error text.

**Packaging**

- Windows 10/11 x64; NSIS per-user; WebView2 `downloadBootstrapper`; Python sidecar via `externalBin`; no auto-update.
- Installer, sidecar, and sample are present after install; uninstall removes them.
- Release artifacts are checksummed; signing is recorded if a certificate is available.

---

## 8. Risks and tenant dependencies

| Risk | Mitigation |
|---|---|
| PyInstaller cold start | Persistent worker; measure one-directory sidecar if needed. |
| Installer/sidecar size | Remove unused PySide6; measure the sidecar; consider a one-directory bundle. |
| pandas/Polars drift | Shared golden fixtures; Python reference oracle until the gate. |
| Excel compatibility | Keep openpyxl in the adapter; first-sheet default; golden XLSX fixtures. |
| OneDrive/network source locks | Read-only source access; temp Parquet in app cache; retry with a clear error. |
| Tenant metadata variance | Snapshot host/tenant/company/division/language; offline cache; approval blocked without a snapshot. |
| Division-specific metadata | Cache key includes division/language where metadata varies; test in the tenant. |
| Credential provisioning | Administrator creates the backend-service or interactive SSO Authorized App; interactive sign-in can use an existing Web app and the consultant's M3 account. Provide a test tenant early. |
| `M3BE-FileAdmin` breadth | Dedicated integration user; least-privilege MI/EVS100 grants; monitor use. |
| Read lookup permissions | Grant only the curated `Lst`/`Get` transactions; no Add/Change; test denial and pagination. |
| EVS100 async semantics | Manual option 20 is the release path; API trigger is pilot-only; no row-success claim. |
| CFT retention | Tenant confirmation; app keeps receipts and never assumes M3 retains the file. |
| Filename/size limits | Unique sanitized names; 10 MB safe ceiling pending tenant measurement; split if needed. |
| Stale approvals | Session/project invalidation; visible stale state; no upload without re-approval. |
| Unsigned SmartScreen | Record unsigned status or sign with a certificate; release notes. |

**Tenant confirmations still required before enabling dependent features**

- Actual CFT retention and whether EVS100 moves/deletes the source file.
- `M3BE-FileAdmin`/`M3BE-FileViewer` enforcement on the file-management API.
- Read authorization for the curated `Lst`/`Get` transactions, their pagination limits, and the M3 audit identity for those reads.
- Which M3 user the queued EVS101/EVS102 job runs as.
- Result-file folder, naming, format, encoding, and retention.
- Whether metadata varies by division or language.
- Whether the tenant supports a delegated/on-behalf-of flow for future user-attributed triggers.
- `EVS100MI/ImportFile` support and activation.

---

## 9. Immediate next actions

1. Slice 1 is locally implemented and packaged; see `docs/slice1-results.md`. Clean-VM, WebView2-absent, and signing checks remain in Slice 10.
2. Slice 2 is locally implemented; see `docs/slice2-results.md`. Source intake, raw profiling, paging, and hash/relink are green.
3. Slice 3 is locally implemented; see `docs/slice3-results.md`. The plan, recipes, conversion tables, column trace, and plan cache are green.
4. Slice 4 is locally implemented; see `docs/slice4-results.md`. Mapping, context, customer identity, validation, ERRORS/Audit export, and the Reference contract browser are green.
5. Slice 5 is locally implemented; see `docs/slice5-results.md`. The migration-set canvas, load order, dependency checks, staleness, and explicit target removal are green.
6. Slice 6 is verified live through interactive SSO; see `docs/slice6-results.md`. CRS610 and MMS200 returned live MI input snapshots, session restore and 401/403 handling are fixed, and the scoped offline cache is in place. The release Settings panel owns interactive sign-in; `/prototype/connection` remains a legacy development tool. Backend-service parity still needs an administrator-provided credential.
7. Slice 7 (read-only M3 record lookup) is locally implemented and packaged; see `docs/slice7-results.md`. Every declared read on the six curated targets is live-verified, including both lists and pagination. The remaining Slice 7 checks are denial, post-EVS100, and the log/artifact scan.
8. Slice 8 is locally implemented, packaged, and verified live; see `docs/slice8-results.md`. Slice 9 (upload, EVS100 handoff, explicit cleanup) is next; it depends on the approved file and the tenant file-API confirmations.
