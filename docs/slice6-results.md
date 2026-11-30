# Slice 6 — Tenant connection and live metadata

**Date:** 2026-11-29
**Branch:** `prototype/cleansing-plan`
**Status:** locally implemented, packaged, and verified live through interactive SSO. The existing authorization-code registration connects as the signed-in M3 user, both MMS200 and CRS610 return live MI input snapshots, and the session survives navigation between workbench pages. The backend-service path remains supported but has not been live-tested with an administrator-provided credential.

## Delivered

### Backend-service connection

- `connection.rs` parses an administrator-provided `.ionapi` file and keeps the
  client secret and optional service-account keys in memory only.
- The token endpoint is `pu + ot`. The app supports:
  - `client_credentials` when the file has only `ci`/`cs`;
  - `password` when the backend-service file also has `saak`/`sask`.
- Tokens are stored in memory with the `expires_in` value and a 30-second safety
  margin. No refresh token, token cache, or persistent browser SSO profile is
  written.
- Only the `.ionapi` path is remembered, in the app-local data directory. The
  old development prototype path in the roaming app-config directory is read
  once and migrated. The secret never leaves the file or Rust memory.
- Summaries expose the app name, host, tenant, grant type, masked client ID, and
  file name. Errors are redacted against the client secret and service-account
  keys; request bodies and tokens are never returned or logged.
- The token path must remain on the authorization host, and all endpoints must
  use HTTPS without embedded credentials.
- `MNS150MI/GetUserData` verifies the token and returns the account's user,
  company, division, language, and date format. A requested company must be
  returned by M3 or the connection is rejected.
- On a 401 the app requests one new token and retries the safe metadata read
  once for backend-service credentials.

### Interactive SSO release option

- The same `.ionapi` parser detects an authorization-code registration from
  `oa`/`ru` when no `saak`/`sask` keys are present. Backend-service files still
  select `client_credentials` or `password`.
- Settings exposes **Sign in and test** for interactive registrations. The app
  opens a WebView2 sign-in window, validates the registered redirect URI and the
  OAuth `state`, captures the bearer token, and calls `MNS150MI/GetUserData`.
- The sign-in window uses a unique cache profile under the app cache directory.
  The profile is cleared and removed when the window closes; no persistent SSO
  profile or refresh token is written.
- Tokens remain memory-only. When an interactive token expires, the app reports
  that sign-in is required instead of attempting a client-credentials grant.
- Starting a new sign-in keeps the current session until the new token is
  validated; closing the window or failing the probe restores the prior session.
- The legacy `/prototype/connection` page remains a development tool.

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

- `cargo test --manifest-path src-tauri/Cargo.toml`: **96 passed**.
  - `.ionapi` parsing, credential redaction, grant selection, token expiry,
    interactive SSO detection, authorization URL, redirect/state validation,
    session preservation on Settings remount, 401-vs-403 handling, tenant-scoped
    MI URL construction, binding normalization;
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
     confirmed the prior validation became **stale**;
  8. loaded `H5SDK_DEV.ionapi` as **Interactive SSO**, opened the ION API sign-in
     window to the Infor sign-in page, and closed it without storing a token;
     the action returned to **Sign in and test**.

### Live SSO and MI metadata

1. Signed in through the ION API window as `MATBRO25`. M3 returned company `750`,
   division `AAA`, language `GB`, and a token expiring in 119 minutes.
2. Navigated to Project and back to Settings. The connection stayed **Connected**
   with “Interactive ION API session is valid”; the restore path no longer
   reloads the credential and drops the in-memory token.
3. Bound the test project to company `750` and refreshed MI metadata for
   MMS200/AddItmBasic and CRS610/Add.
4. The first MMS200 attempt used run division `001` and was denied. The app kept
   the session and showed the 403 permission error instead of claiming the token
   expired. Changing that run's division to `AAA` and refreshing produced:
   - `MMS200MI/AddItmBasic · division AAA · GB` — **MI snapshot**, hash
     `1f1d6c939f1d2419867da98894c7d201469cf5a1e85a7ae80eea2c7a8e86ac2f`;
   - `CRS610MI/Add · division unassigned · GB` — **MI snapshot**, 42 fields,
     hash `9fd75ffa21a3bbf68e6efbd1db2ee1841769104a4984da1740f8f9744e501ef9`.
5. Re-running the refresh returned `0 refreshed, 2 unchanged`, confirming the
   immutable snapshot reuse path.

### Credential status

The available development `.ionapi` files are authorization-code Authorized
Apps. A client-credentials request against them returns:

```text
unsupported_grant_type: Unsupported grant type client_credentials.
Expected one of authorization_code
```

That is expected: the release app now selects **Interactive SSO** for those
files, opens the sign-in window, and requires a fresh sign-in when the token
expires. A backend-service `.ionapi` with client credentials or `saak`/`sask`
still uses the direct token path. Live `MRS001MI/LstAdtFieldInf` captures now
exist for CRS610 and MMS200; the backend-service path still needs an
administrator-provided credential for a side-by-side check.

### Installer

- Artifact: `src-tauri/target/release/bundle/nsis/M3 Migration Workbench_0.1.0_x64-setup.exe`
- Size: 69,761,337 bytes (66.53 MiB)
- SHA-256: `F123319D2E714F48B6684AAFBC18A434F83EAAE3E4CB5AED50A4D1A52E7D13DE`
- Bundled sidecar unchanged from Slice 5: 63,584,996 bytes (60.64 MiB).
- `scripts/smoke-installed.ps1` passed: silent install, installed sidecar
  ping/read/apply/export, installed app window ready, silent uninstall.
- Supersedes the earlier Slice 6 installer (`109A095C…6D8381`) and the Slice 5
  installer (`AA6F03EE…05B61F`).

## Limits and follow-ups

- MDP table/program browsing remains development-only. Release Reference uses
  MI-provided `FILE`/`LNTH` lineage as advisory physical context; MDP does not
  override MI input rules. A release MDP browser can be added without changing
  the authority rule.
- Approval and upload gates are Slice 8/9. Clearing the cache currently makes
  validation stale and falls back to the template; the approval gate must also
  refuse a template-only contract when it lands.
- Live tenant metadata capture is verified for CRS610 and MMS200 through
  interactive SSO. The backend-service path remains available for a dedicated
  integration identity but needs its own live comparison.
- The MMS200 run needed division `AAA` to match the signed-in user's access;
  division `001` returned a 403. The app now preserves the session on a 403 and
  shows the permission error.
- Token refresh is reactive (expiry/401); interactive SSO requires a fresh
  sign-in, and there is no background refresh.
- One `.ionapi` path is remembered at a time. Tenant caches remain on disk until
  the explicit clear action, including after **Forget**.
- No diagnostic log or support bundle is written yet; Slice 10 owns that.
