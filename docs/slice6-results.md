# Slice 6 — Tenant connection and live metadata

**Date:** 2026-11-29
**Branch:** `prototype/cleansing-plan`
**Status:** locally implemented and exercised through the Tauri app with a cached MI snapshot. A real tenant refresh is blocked until an administrator supplies a backend-service `.ionapi`; the available development credentials only allow the authorization-code flow.

## Delivered

### Backend-service connection

- `connection.rs` parses an administrator-provided `.ionapi` file and keeps the
  client secret and optional service-account keys in memory only.
- The token endpoint is `pu + ot`. The app supports:
  - `client_credentials` when the file has only `ci`/`cs`;
  - `password` when the backend-service file also has `saak`/`sask`.
- Tokens are stored in memory with the `expires_in` value and a 30-second safety
  margin. No refresh token, token cache, or browser SSO profile is written.
- Only the `.ionapi` path is remembered, in the app-local data directory. The
  old development prototype path in the roaming app-config directory is read
  once and migrated. The secret never leaves the file or Rust memory.
- Summaries expose the app name, host, tenant, grant type, masked client ID, and
  file name. Errors are redacted against the client secret and service-account
  keys; request bodies and tokens are never returned or logged.
- The token path must remain on the authorization host, and all endpoints must
  use HTTPS without embedded credentials.
- `MNS150MI/GetUserData` verifies the token and returns the service account's
  user, company, division, language, and date format. A requested company must
  be returned by M3 or the connection is rejected.
- On a 401 the app requests one new token and retries the safe metadata read
  once.

### Project binding and rebind

- `ProjectManifest` is schema version 2. Version-1 projects open and migrate in
  memory: the tenant language defaults to `GB` and the project company is
  aligned with the tenant binding.
- A project binds to one ION host, tenant, company, and metadata language.
  Divisions remain per target run.
- `project_bind_tenant` requires an explicit `rebind` flag when the host,
  tenant, or company changes. Every bind, language change, and rebind is
  recorded in `binding_history`.
- A bound project rejects an offline company change; the consultant must rebind.
- A bind/rebind/language change clears validation output and the cached migration
  set. Source files, plans, and mappings stay.
- Changing a run's division removes that run's validation output and the cached
  migration set. Changing the company clears all validation output.
- `MappingPanel` disables the company field when the project is bound and tells
  the user to change the binding in Settings.

### MI input snapshots

- `metadata.rs` fetches MI **input** fields from
  `MRS001MI/LstAdtFieldInf` with `TRTP=I` and the tenant context
  (`cono`, `divi`, `lanc`).
- The rich request asks for `FLNM,TYPE,LENG,FLDS,MAND,FLDP,LNTH,FILE,FRPO,TOPO`.
  If the tenant rejects one of the enrichment columns, the app retries once with
  `FLNM,TYPE,LENG,FLDS` and records the snapshot quality as `basic`.
- `MAND` accepts `1/0`, `Y/N`, `true/false`, and blank/unknown; unknown mandatory
  status falls back to the curated template.
- Snapshots are immutable and content-addressed. The layout is:

  ```text
  <app-local-data>/metadata/v1/<host-hash>/<tenant>/<company>/<division>/<language>/<program>/<transaction>/<trtp>/<content-hash>.json
  <app-local-data>/metadata/v1/.../<trtp>/current.json
  ```

- Path segments are sanitized; the ION host is hashed. A cache is never read
  across a different host, tenant, company, division, language, program,
  transaction, or direction.
- `current.json` and snapshot files are written with temp-file + rename. A cached
  read verifies schema version, source scope, content hash, and that the pointer
  matches the snapshot.
- The snapshot records host, tenant, company, division, language, program,
  transaction, `TRTP=I`, fetch time, quality, field count, and content hash. The
  transaction version is currently `null`; the content hash is the identity.
- `metadata_status` reports each target's live/template/unavailable source,
  snapshot age, field count, and error. `metadata_clear` removes the current
  project's host/tenant/company scope only.
- A corrupt or mismatched snapshot falls back to the curated template with an
  explicit `metadata_error`; validation records that error instead of silently
  pretending the live contract was used.

### Metadata authority

- `contract::contract_for` resolves a target run against the cached MI input
  snapshot. MI fields replace the template field list; template-only fields are
  removed and live-only fields are added.
- Live `LENG`, `MAND`, and `TYPE` override template length, required, and type.
  `FLDP` is stored and enforced for numeric fields; `FILE` and `LNTH` are shown
  as advisory physical lineage.
- `CONO` and `DIVI` are retained from the template as context-only fields even
  when the MI response does not list them.
- Defaults and code tables are retained only for fields that exist in the live
  input layout.
- Template drift is recorded as advisory `missing_in_live`, `added_by_live`,
  `required_changed`, `length_changed`, `type_changed`, and
  `description_changed` entries. Missing template fields become blocking only
  when a mapping still targets them.
- Validation summaries record `metadata_source`, snapshot content hash,
  snapshot fetch time, a human-readable scope line, and any metadata error.
  Staleness includes the snapshot hash and fetch time.
- The migration-set fingerprint already includes the resolved contract hash, so
  a changed MI snapshot marks dependent cross-checks stale.

### Surfaces

- **Settings** now has:
  - connection file selection and restore;
  - connect/test with company, division, and language;
  - project bind/rebind controls and binding history;
  - per-target MI snapshot status and refresh;
  - refresh-all, clear-cache, and forget controls;
  - a metadata-only diagnostics placeholder for Slice 10.
- **Reference** loads the resolved contract view. It shows a **Live MI input** or
  **Curated template** badge, snapshot age/quality, advisory drift, live field
  descriptions, type/length/decimals, and table lineage.
- **Mapping/validation** shows a live MI snapshot chip, the bound company, live
  field rules, and the template fallback when metadata is unavailable.
- **Migration set** cards show whether each member uses an MI snapshot or the
  template.
- The interactive SSO prototype remains compiled only in development builds and
  is linked from Settings only in development.

## Verification

- `cargo test --manifest-path src-tauri/Cargo.toml`: **90 passed**.
  - `.ionapi` parsing, credential redaction, grant selection, token expiry,
    tenant-scoped MI URL construction, binding normalization;
  - snapshot content addressing, scope isolation, immutability, corruption
    detection, live-vs-template field application, drift, context retention;
  - project schema migration, explicit rebind, binding history, bound-company
    rejection, division-change reporting;
  - live numeric syntax/scale validation.
- `python -m pytest -q`: **128 passed**.
- `npm run check`: **0 errors, 0 warnings**.
- `npm run build`: production build passes.
- Running Tauri app, with a deterministic MI snapshot seeded into the cache:
  1. restored the remembered `.ionapi` and showed host/tenant/grant without any
     secret or token;
  2. bound a project to host/tenant/company/language and recorded history;
  3. showed template metadata before the seed and live snapshot metadata after it;
  4. resolved `ITNO` to live length 20 and required, retained `CONO`, added the
     live-only field, and reported 114 advisory template differences against the
     synthetic fixture snapshot;
  5. linked a two-row item source, saved the suggested mapping, and validated with
     `metadata_source=mi`, the exact snapshot hash, and the scope line
     `host · tenant · language GB · MMS200MI/AddItmBasic · TRTP=I`, with no errors;
  6. rendered **MI SNAPSHOT**, **SCOPE MATCHES**, and **BOUND** in Settings and the
     live badge and live-only field in Reference;
  7. cleared the scoped cache, confirmed the target fell back to **Template**, and
     confirmed the prior validation became **stale**.

### Credential test limit

The available development `.ionapi` files are authorization-code Authorized
Apps. A client-credentials request returns:

```text
unsupported_grant_type: Unsupported grant type client_credentials.
Expected one of authorization_code
```

The app surfaces that message without exposing the secret or token and does not
store a token. A real `MRS001MI/LstAdtFieldInf` response could not be captured
until the administrator provides a backend-service `.ionapi` (client credentials
or service-account keys). The rich-column fallback is therefore verified by unit
tests and the synthetic snapshot, not against the tenant.

### Installer

- Artifact: `src-tauri/target/release/bundle/nsis/M3 Migration Workbench_0.1.0_x64-setup.exe`
- Size: 69,736,113 bytes (66.51 MiB)
- SHA-256: `109A095C52D3DA00289E1099CE8601B9F0F381EB5A70C325A76FF552AE6D8381`
- Bundled sidecar unchanged from Slice 5: 63,584,996 bytes (60.64 MiB).
- `scripts/smoke-installed.ps1` passed: silent install, installed sidecar
  ping/read/apply/export, installed app window ready, silent uninstall.
- Supersedes the Slice 5 installer (`AA6F03EE…05B61F`).

## Limits and follow-ups

- MDP table/program browsing remains development-only. Release Reference uses
  MI-provided `FILE`/`LNTH` lineage as advisory physical context; MDP does not
  override MI input rules. A release MDP browser can be added without changing
  the authority rule.
- Approval and upload gates are Slice 8/9. Clearing the cache currently makes
  validation stale and falls back to the template; the approval gate must also
  refuse a template-only contract when it lands.
- A backend-service credential and a real tenant metadata capture are still
  required for pilot sign-off.
- Token refresh is reactive (expiry/401); there is no background refresh.
- One `.ionapi` path is remembered at a time. Tenant caches remain on disk until
  the explicit clear action, including after **Forget**.
- No diagnostic log or support bundle is written yet; Slice 10 owns that.
