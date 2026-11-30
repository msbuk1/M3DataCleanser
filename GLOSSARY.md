# Glossary

Domain and architecture terms as this codebase uses them. Add a term when it
starts carrying decisions.

Terms citing `app/core/` describe the legacy Python application. Workbench terms
describe the Tauri product; where the two differ, the workbench term is explicit.

- **Issue** — one finding from any stage: a defect, a skipped step, or a change
  that was made. Recorded as a frozen `Issue` with `kind`, `severity`, `stage`,
  `row`, `field`, `before`, `after`, `message`, `target` (the catalogue name it
  belongs to, e.g. `CRS610.json`).
- **Kind** — what happened (`missing_column`, `mandatory_blank`, `too_long`,
  `bad_format`, `duplicate_key`, `bad_code`, `orphan`, `skipped`, `changed`,
  `deduped`). One kind per rule, so tests assert on the kind, not on prose.
- **Severity** — how loudly an issue is treated: `error` blocks a clean load,
  `warn` needs review, `note` is audit trail. Assigned per kind in
  `app/core/issues.py`, never inferred by a consumer.
- **Stage** — where in the pipeline an issue arose: `check`, `recipe`, or
  `cross` (cross-target orphan checks). `derive` is reserved and currently
  unused.
- **Source row** — the stable, 0-based row identity assigned when a file is
  loaded (`src_row`, carried as the frame's index). It survives recipes,
  mapping, and validation; it appears in ERRORS/Audit as `row` where applicable,
  but is never a column in the EVS100 load file.
- **Issues module** — `app/core/issues.py`: the legacy collector and the only
  place that defines kinds, severities, and the two frame projections
  (full, and legacy for the ERRORS sheet). The workbench owns the same record
  shape in Rust.
- **Project** — the resumable workbench container: manifest, target runs,
  source references and hashes, evidence, and tenant/company binding. Divisions
  are per target run.
- **Target run** — one target's source, cleansing plan, mapping, metadata
  snapshot, division, validation, generated file, approval, upload, and cleanup
  receipts.
- **Source reference** — the target run's canonical source path, SHA-256, size,
  modification time, and row/column counts. The source file is not copied into
  the project. A missing or changed source marks the run stale until relinked.
- **Source profile** — the raw-source finding set computed in Rust from the
  canonical Parquet: missing values, distinct values, duplicate candidates,
  whitespace, case collisions, length, patterns, and samples. It is descriptive,
  not a cleansing decision.
- **Canonical source table** — the Parquet cache keyed by the source SHA-256,
  with `src_row` first. It is derived data; the original CSV/XLSX remains
  authoritative, and the cache can be rebuilt from it.
- **Cleansing plan** — an ordered list of recipe steps for one target run:
  enable/disable, parameters, notes, and a version. One step targets one column;
  table actions such as deduplication are explicit. Saved under
  `<project>/plans/<target-run-id>.json`.
- **Recipe step** — one deterministic pandas action: the eight legacy operations
  (`trim`, `change_case`, `find_replace`, `normalize_number`, `normalize_date`,
  `map_codes`, `fill_defaults`, `drop_duplicates`) plus `truncate`, `pattern`,
  `fill`, and conversion-table `lookup`.
- **Column trace** — the raw value and each applied step's value for one column,
  keyed by `src_row`. A dedupe leaves later stages empty for removed rows.
- **Conversion table** — a source-to-target mapping. Curated tables are shared
  from `templates/code_tables.json`; project custom tables are imported from a
  two-column CSV. Coverage reports mapped/unmapped values and over-length target
  values against a declared field length.
- **Over-length conversion** — a mapped target value longer than the destination
  field. It is surfaced as **Blocks approval**; the approval gate is implemented
  in Slice 8.
- **Plan cache** — derived cleaned Parquet, issues Parquet, and column trace keyed
  by source hash, plan version, and conversion tables. The cache can always be
  rebuilt from the source and plan.
- **Target** — one M3 MI target, composed of a template's field specs and the
  tenant code tables that apply to it: `fields`, `required`, `keys`, `defaults`,
  `code_columns`, `cross_checks`, `order`. Loaded by name through the catalogue.
- **Target catalogue** — the curated target definitions in `templates/`, loaded
  by `Targets`. The legacy Python implementation is `app/core/targets.py`; the
  workbench bundles the same catalogue as resources. It is the only reader of
  `templates/`.
- **Target contract** — the MI program/transaction, keys, field names,
  descriptions, lengths, required flags, defaults, code tables, and optional
  rules loaded for one target. The bundled template is the offline baseline;
  a bound project with a cached MI input snapshot resolves the contract from
  live `MRS001MI/LstAdtFieldInf` metadata instead.
- **Mapping** — target field → source column assignments stored per target run.
  Only mapped fields, target defaults, context, and customer identity fields
  enter the prepared table.
- **Prepared table** — the mapped target table after defaults, company/division
  context, and customer identity have been applied. It still carries `src_row`
  and is the input to validation and review export.
- **Validation** — the target-contract checks over the prepared table: required
  columns/blanks, lengths, key spaces/duplicates, code tables, email, and missing
  context. Issues retain `src_row` and a target id.
- **Customer identity policy** — the project-level rule for customer numbers:
  explicit CUNO mapping, direct legacy number, or a recorded sequence. `YREF`
  stores the legacy number; `ALCU` mirrors its first ten characters; sequence
  assignments are retained in `customer-sequence.json`.
- **Company/division context** — offline `CONO` selected once per project and
  `DIVI` recorded per target run. Missing context blocks validation. `CONO` and
  `DIVI` are context-only fields: they are never auto-suggested, saved as
  source mappings, or taken from source data, so a source column cannot
  override the project/run context.
- **Blocks approval** — the validation or conversion state when an error or
  target-length overflow exists. Review export is still allowed; approval/upload
  is not.
- **Review export** — `M3_READY_*.csv` plus `ERRORS_*.xlsx` (ERRORS + Audit
  sheets) and MAPPING/PLAN snapshots produced before approval. The Audit sheet
  carries before/after, recipe step, source hash, and plan/mapping/context
  metadata.
- **Cross-check** — a structured entry in a template's `cross_checks`:
  `{parent, parent_keys, child_keys}`. Executed by the migration set, never by a
  hardcoded function. Keys are compared by position and normalized with trim +
  upper, so a child `PRNO` can be checked against a parent `ITNO`. Execution
  reads the validated outputs and
  yields an `orphan` error with `src_row` when no parent matches, a
  `missing_key` warning for blank or unmapped keys, and a `missing_parent`
  warning when the declared parent target is not in the set.
- **Migration set** — the project's target runs in load order, keyed by target,
  with cross-target checks and staleness. The legacy implementation is
  `app/core/migration.py`; the workbench owns it in `MigrationSet`, with results
  and member fingerprints in `<project>/migration/set.json`.
- **Tenant binding** — the project's fixed ION host, tenant, company, and
  metadata language. Divisions stay per target run. Changing the scope requires
  an explicit rebind, which is recorded in `binding_history` and clears
  validation and migration results.
- **MI input snapshot** — an immutable, content-addressed cache of the MI
  transaction input layout (`TRTP=I`) for one host, tenant, company, division,
  language, program, and transaction. Its content hash identifies the exact
  metadata used by validation; a missing or cleared snapshot falls back to the
  template and makes prior validation stale.
- **Metadata authority** — MI input metadata decides field existence, required
  status, length, type, and decimals. The curated template is the offline
  baseline, and MDP table/program metadata is advisory physical context only.
- **Template drift** — an advisory difference between the curated template and
  the live MI input layout (`missing_in_live`, `added_by_live`,
  `required_changed`, `length_changed`, `type_changed`,
  `description_changed`). Drift becomes blocking only when a mapping targets a
  field the live transaction does not accept.
- **Codes** — `app/core/codes.py`: the synonym vocabulary (canonical value ->
  known spellings) and the column -> domain map. Loaded from
  `templates/code_tables.json` (`aliases`) through the target catalogue.
  `canonical()` says what a value means; it deliberately does not consult the
  tenant's allowed values, which stay per target in `Target.code_columns`.
- **Domain** — a vocabulary a column belongs to: country, currency, uom, status,
  payment, account. `Codes.domain_for(column)` is the only column -> domain map.
- **Config** — `app/core/settings.py`: the one seam for local settings.
  `Config(path, environ)` reads environment overrides, then the file, then
  defaults; `update()` writes only the file; recent files (newest ten, existing
  only) are owned here. `CONFIG` is the app's instance.
- **Session** — the active workbench state for one target run: source,
  cleansing plan, mapping, validation, generation, and approval. The legacy
  Python `app/core/session.py` also owned the migration set; the workbench
  separates `Project` and `MigrationSet`.
- **Parity gate** — the evidence required before the Tauri app becomes the only
  supported migration path: golden fixtures for the durable migration core plus
  one real pilot, signed off by the product owner.
- **Golden fixture** — a shared source file, expected cleaned/mapped output,
  expected issues, and expected export used to compare Python and Tauri behavior.
- **Reference oracle** — the Python app's transition role: runnable for
  comparison and fixture generation, not supported for production migrations,
  and receiving no new features.
- **Audit sheet** — the second sheet in the ERRORS workbook. It carries
  before/after, stage, recipe step, dedupe source rows, source hash, and
  plan/table snapshots while the seven-column ERRORS sheet stays compatible.
- **CUNO policy** — a project-level rule for assigning customer numbers:
  explicit mapping, a recorded sequence, or direct legacy-number mapping.
  Changing it invalidates validation and approval.
- **Tenant context** — the host/tenant/company identity a project is bound to.
  Divisions vary per target run and are recorded with each run; metadata
  snapshots and caches are scoped to the tenant/company and, where applicable,
  the division and language.
- **Backend-service credential** — the administrator-provided `.ionapi` used
  with the client-credentials or service-account password grant. The client
  secret and service-account keys stay in the file; access tokens stay in
  memory.
- **Interactive SSO credential** — the administrator-provided `.ionapi` for an
  authorization-code Authorized App. The app opens a sign-in window with an
  ephemeral WebView2 profile, keeps the bearer token in memory, and removes the
  profile when the window closes.
- **EVS100 CSV** — the deterministic load file generated from the validated
  target. Its name follows `<free-name>-<MIProgram>.<Transaction>.csv`; it
  contains the prepared MI field headers and rows, no `src_row`, and `yyyymmdd`
  dates.
- **Generation record** — the evidence record for one generated EVS100 CSV:
  file name, SHA-256, size, rows, source hash, plan/mapping versions, contract
  hash, metadata snapshot, and validation report hash.
- **Approval record** — the human approval of one exact generation: approver,
  authenticated ION user, timestamp, tenant/company/division, all input hashes,
  validation summary, file hash, execution identity, and trigger mode.
- **Remote file name** — the EVS100 load-file name used in `FileImport`. It adds
  a short target-run token to the generated name so separate runs do not collide
  while keeping the `-<MIProgram>.<Transaction>.csv` suffix.
- **Upload receipt** — the evidence record for one upload or replace: tenant,
  company, division, target, local and remote names, hash, size, rows, HTTP
  status, list metadata, approver, operator, authenticated identity, execution
  identity, trigger mode, and timestamps.
- **Cleanup receipt** — the evidence record for one explicit remote delete:
  the exact file name, recorded hash/size, HTTP status, list metadata before and
  after, operator, authenticated identity, execution identity, outcome, and
  timestamp. A failed delete is recorded and the file remains; an unverified
  delete is recorded as unverified and must be checked in `FileImport`.
- **EVS100 option 20** — the manual M3 Data Import step that reads a file from
  `FileImport` and performs the business import. The workbench hands off to this
  step; it does not claim row-level success.
- **Operator** — the human performing the upload or cleanup. It is recorded
  separately from the authenticated ION API identity and from the approver.
- **Execution identity** — the identity M3 will attribute an upload or import
  to. It is distinct from the approving human, the operator, and the
  authenticated service account.
- **Upload receipt** — the app-side record of a remote upload: tenant/company/
  division, target, filename, hash, size, HTTP status, list metadata, and any
  job ID. It contains no secrets.
- **Cleanup receipt** — the app-side record of an explicit remote-file delete
  and its verification. It is separate from project deletion or `Forget`.
- **Support bundle** — a user-initiated, redacted diagnostic export. It may
  include metadata and selected error text; it never includes secrets, tokens,
  request bodies, or row data.
- **Project evidence chain** — the source reference/hash, cleaned snapshot,
  plan/mapping, metadata snapshot, validation report, generated file, approval,
  upload receipt, cleanup receipt, and audit kept for the life of the project.
- **Reference record lookup** — a target-scoped, read-only `Lst`/`Get` query for
  an existing M3 record. Results are paged and session-only; it is not
  reconciliation and never writes.
