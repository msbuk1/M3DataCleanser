# Metadata validation and offline-cache facts

**Ticket:** [#5](https://github.com/msbuk1/M3DataCleanser/issues/5)
**Date:** 2026-11-28
**Audited code:** `origin/main` at `5e1b15b` (2026-11-28, "Add persistent M3 metadata catalogs and MI transaction discovery"). The `research/metadata-validation` branch is based on `caccd54` and does not contain `src-tauri/src/ionapi_prototype.rs`; all code references below are pinned to `origin/main@5e1b15b`.
**Status:** research only. No implementation. Whether a metadata mismatch blocks a migration or is advisory belongs to ticket #8.

## Executive answer

**MI transaction input metadata is authoritative for source-to-MI mapping validation. MDP table metadata is physical table/column context, not the transaction contract.** The MI layers are the API program, transaction, and transaction-field definitions in MRS001/MRS002/MRS003; the runtime equivalents are `MRS001MI/LstPrograms`, `LstTransactions`, and `LstFields` (with `LstAdtFieldInf` as an enriched field listing) ([Infor API metadata][infor-api-metadata], [Infor upload widget][infor-upload-widget], [Infor Odin metadata call][odin-runtime]). MDP describes installed tables, columns, keys, and file/program relationships; its table-column endpoint even exposes a required flag, but that is a base-table property, not "this MI transaction requires this input" ([Infor MDP overview][infor-mdp-overview], [Infor MDP table metadata][infor-mdp-table-metadata]).

**The current implementation does not yet satisfy "live MI metadata validation with an offline cache."** It fetches `LstAdtFieldInf` without `MAND`, `FLDP`, `LNTH`, or `FILE`; defaults the field set to **output** (`TRTP=O`) rather than input; keeps MI field metadata only in the webview; and never connects metadata to `Target`/`Session` validation. The MDP/program/transaction caches are tenant-only, write `version.json`/`program-version.json` but never read them, and have no TTL, schema version, content hash, atomic write, or host/environment isolation ([code refs below](#4-cache-contract-facts-and-recommendation)).

**Recommended contract:** persist immutable metadata snapshots keyed by ION host + tenant + metadata kind + program/transaction/type/language/table/component + source metadata version or content hash + cache schema version. Validation must record which snapshot it used. MI input fields supply `name`, `type`, `length`, `decimals`, `mandatory`, and table lineage; MDP table metadata is a cross-check. Cached reads must work without a bearer token. A tenant change must clear all live metadata UI state and must never read another tenant's cache.

## 1. Which metadata owns which fact

The Infor documentation separates three relevant surfaces.

### 1.1 MI API metadata

API metadata has three levels: API programs (MRS001), transactions (MRS002), and transaction fields (MRS003). Tenant-aware APIs such as `MDBREADMI` and `CMS100MI` can be edited; standard Infor-delivered APIs can only be viewed ([Infor API metadata][infor-api-metadata]). MRS003 records input/output layout, field name, length, type, and mandatory status; an Infor example shows `STYN` mandatory and `ITNO` not mandatory for an input layout ([Infor MRS003 example][infor-mrs003-example]).

The documented metadata transactions used for upload-style tooling are `MRS001MI/LstPrograms`, `LstTransactions`, and `LstFields` ([Infor upload widget][infor-upload-widget]). Infor's own Odin SDK uses `MRS001MI/LstAdtFieldInf` for per-transaction output-field metadata, requesting `FLNM,TYPE,LENG,FLDS` with `TRTP=O` ([Odin runtime][odin-runtime]); `LstAdtFieldInf` is therefore a valid metadata transaction, not an invention of this repo. The field lists differ in richness: generated M3 client code shows `LstFields` returning `FLNM`, `FLDS`, `LENG`, `TYPE`, and `MAND`, while `LstAdtFieldInf` additionally exposes `FLDP` (decimals), `LNTH` (length in table), `FILE` (table), `VMAP`, and positions/limits ([generated LstFields][m3h5-lstfields], [generated LstAdtFieldInf][m3h5-lstAdtFieldInf]). The generated client is corroboration, not an Infor manual; confirm the exact codes in the target tenant.

### 1.2 MDP table metadata

MDP contains files (tables), fields (columns), and relationships between files-programs and program-files; it generates metadata for a unique M3 BE customer installation from installed components ([Infor MDP overview][infor-mdp-overview]). MDP is updated when fixpacks, servicepacks, components, or languages are applied ([Infor MDP update][infor-mdp-update]).

The documented MDP REST APIs are split:

- Table metadata: `analytics/getMetadataVersion` (opaque metadata version), `analytics/getTableColumns` (base MVX table columns with key count, required flag, and the usual entity data; large response), and `analytics/getTables` (standard MVX tables) ([Infor MDP table metadata][infor-mdp-table-metadata]).
- General metadata: `les/getColumnsUsedByTable/{tableName}/{component}` (columns for one table, "same data in the MDP Client"), `les/getPrograms`, and `les/getTables` ("all tables") ([Infor MDP metadata][infor-mdp-metadata]).

MDP REST responses are available in XML and JSON ([Infor MDP REST APIs][infor-mdp-rest-apis]).

### 1.3 Current static templates

The shipping Python app does not use either live source. `Target` is built from `templates/*.json`; `required` is copied from each field's `required` flag, and the fields dictionary is the entire template field set ([targets.py][code-targets]). `Session.validate()` applies the mapping, then `prepare()`/`check()` against that target, and `check()` validates only `target.fields` ([session.py][code-session], [validate.py][code-validate]). The templates are generated by a regex parser over the local `docs/* — API Reference.md` captures ([build_templates.py][code-build-templates]); those captures contain a placeholder `http://example.io` and no Infor document version ([local MMS200 reference][local-mms200-reference]). They are a useful curated/offline baseline, but they are not a live or formally versioned Infor contract.

## 2. Authority rule for mapping validation

Use this precedence:

1. **MI input layout is authoritative for what the target transaction accepts.** Scope by `program + transaction + TRTP=I`. Field names, input-only fields, mandatory flags, lengths, and decimals come from this layout. Output metadata (`TRTP=O`) describes what the transaction returns and must not be used as the input contract.
2. **The curated template is a fallback/baseline, not the authority.** If live MI input metadata contradicts a template, the live MI layout wins; the difference should be recorded as template drift. The template remains useful offline and for the curated release-1 target list.
3. **MDP table metadata is advisory context.** Use it to confirm that an MI field's `FILE`/`LNTH` lineage is plausible, to browse `OCUSMA`-style tables, and to inspect physical keys. Do **not** use table `required` or table length to override MI `MAND` or `LENG`. A table column can be physically required while the MI transaction supplies a default or does not expose it; an MI input can be mandatory while the underlying table column is nullable. MDP's own overview describes physical files/fields/relationships, not transaction acceptance rules ([Infor MDP overview][infor-mdp-overview]).
4. **MDP metadata version is not an MI metadata version.** It is documented under table metadata and returns "the metadata version" for MDP ([Infor MDP table metadata][infor-mdp-table-metadata]). The MI API repository has its own cache lifecycle: it is refreshed when the M3 Coordinator restarts or when the API cache is manually flushed, and MRS001 metadata can be changed independently ([Infor API refresh][infor-api-refresh]). Treat the two version domains separately.

A useful consequence: if MDP and MI disagree on length or required, that is not a mapping failure. It is metadata drift/context. If MI and the static template disagree, the mapping rule should follow MI, with a drift issue naming both values.

## 3. How to compare field facts

### 3.1 Names

- Normalize only for matching: trim and uppercase. Then require an exact match against the MI input field set. Do not use fuzzy/contains matching for validation; the current `suggest_mapping()` contains match is a suggestion feature only ([mapping.py][code-mapping]).
- Scope names by `program`, `transaction`, and `TRTP`. The same field name can have different length, mandatory status, or presence in input versus output layouts.
- Report an unknown field when a mapped target field is absent from the MI input layout. Current validation only iterates `target.fields`, so extra mapped columns are ignored rather than flagged ([validate.py][code-validate]).
- Preserve the MI metadata's own field order/positions (`FRPO`/`TOPO` where available) for display and change detection; do not reorder the transaction contract.

### 3.2 Types

- Use MI `TYPE`, not MDP `dataType`, as the validation type. Odin maps `A` to string, `N` to numeric, and `D` to date ([Odin metadata types][odin-metadata-types]); the generated C# metadata comments mention only `A`/`N`, so confirm the live code set.
- MI input dates use `yyyyMMdd`; numeric input uses `.` as decimal separator ([Odin MIRecord docs][odin-mirecord]). Validate the source string's format rather than coercing silently.
- For `A`, validate as text. For `N`, validate numeric syntax, total length, and decimal places. For `D`, validate the M3 date format. Do not treat a source pandas dtype as the M3 type.
- The current field struct carries only `name`, `data_type`, `length`, and `description`; it has no `mandatory` or `decimals`, and no date-specific rule. The table-column struct has `decimals` and `key_count` but also no `required` ([ionapi_prototype.rs][code-mi-metadata-struct], [page.svelte][code-page-metadata-type]).

### 3.3 Length and decimals

- MI `LENG` is the transaction field length; MI `FLDP` is the number of decimal places (available from `LstAdtFieldInf`). `LNTH` is "length in table" and must not be substituted for `LENG` ([generated LstAdtFieldInf][m3h5-lstAdtFieldInf]).
- For `A`, count the characters/positions accepted by the transaction. For `N`, `LENG` includes sign and decimal characters; `FLDP` constrains the fractional part. For `D`, the M3 API format is 8 characters.
- Current code requests only `LENG` and ignores `FLDP`/`LNTH` ([ionapi_prototype.rs][code-mi-metadata-call]). The generated template fields carry `len` and a coarse `string`/`number` type ([MMS200_Basic.json][code-template-mms200]), but no `FLDP`-style decimals or MI `MAND`, so decimal and live date constraints are not represented.
- Unknown: whether M3 `A` lengths are bytes or characters for non-ASCII values. The current Python validator counts Python characters and the Rust validator counts Rust `char`s, which may differ from M3's position semantics. Verify with a non-ASCII field before treating length as exact.

### 3.4 Required/mandatory

- Use MI `MAND` from the **input** layout as the mandatory fact. `MAND` is a 1-character mandatory indicator in the generated clients; its exact encoding (`1/0`, `Y/N`, etc.) must be confirmed from a live response ([generated LstFields][m3h5-lstFields], [generated LstAdtFieldInf][m3h5-lstAdtFieldInf]).
- Apply defaults before deciding that a required field is effectively blank, but distinguish "provided" from "defaulted": a mandatory field satisfied only by a target default is not the same as a source-provided value. Current `prepare()` fills target-level defaults before `check()`; `check()` only exempts a field when the field spec itself has a `default` key, and the generated templates do not carry one ([validate.py][code-validate], [targets.py][code-targets]). The validation result also does not record that a value was defaulted.
- Do not use MDP's table `required` flag as a substitute. `analytics/getTableColumns` documents a required flag on base table columns ([Infor MDP table metadata][infor-mdp-table-metadata]); that is a physical-table fact.
- Current backend defaults `TRTP` to `"O"` and the UI defaults the field set to Output ([ionapi_prototype.rs][code-mi-metadata-call], [page.svelte][code-page-field-set-select]). This is the single most important semantic gap for migration validation.

### 3.5 Program/transaction versions

- `LstTransactions` exposes `VERS` ("Movex version/release"), change date/time, change number, and status ([generated LstTransactions][m3h5-lsttransactions]). Treat `VERS` as an opaque label, not semver. Status is also present; the current parser ignores both and keeps only name/description ([ionapi_prototype.rs][code-transaction-parser]). MDP's Compare MI view is a human-facing drift report for new programs/transactions/fields and field type/length/description ([Infor compare][infor-compare]).
- `LstAdtFieldInf`/`LstFields` may not carry a transaction-level version. A robust MI snapshot identity is therefore a hash of the canonical field records (including input/output, `LENG`, `FLDP`, `MAND`, `TYPE`, `FRPO`/`TOPO`, `FILE`) plus, when available, `VERS`/change fields from `LstTransactions`.
- MDP catalogs have `analytics/getMetadataVersion` ([Infor MDP table metadata][infor-mdp-table-metadata]). Store that opaque value with the table/program catalog.
- Never compare an MI snapshot to an MDP metadata version. Never parse either version as semver. Compare equality/hash, and record the comparison result.

### 3.6 Comparison matrix

| Fact | Authoritative source | Cross-check | Rule |
|---|---|---|---|
| Field exists | MI input `FLNM` | static template; MDP column | exact after trim/uppercase; unknown input field is a finding |
| Required | MI input `MAND` | template `required`; MDP table required | MI wins; distinguish provided vs defaulted |
| Type | MI `TYPE` | template `type`; MDP `dataType` | validate A/N/D semantics; no silent coercion |
| Length | MI `LENG` | template `len`; MDP `length`/`LNTH` | MI wins; `LNTH` is table length, not API length |
| Decimals | MI `FLDP` | MDP `decimal` | MI wins; only meaningful for N |
| Table lineage | MI `FILE`/`LNTH` | MDP table/column | advisory cross-check, not acceptance |
| Version | MI snapshot hash / `VERS`+change fields | MDP `getMetadataVersion` | separate domains; never substitute |
| Field set | MI input layout | — | output-only fields are not valid inputs |

## 4. Cache contract facts and recommendation

### 4.1 Current cache layout

Metadata lives under `app_local_data_dir()/m3-table-metadata/{tenant}` ([ionapi_prototype.rs][code-cache-dir]). The fixed files are:

| Data | File | Version handling |
|---|---|---|
| Table catalog | `master-tables-v2.json` | `v2` is hardcoded in the filename |
| Table metadata version | `version.json` | written from `analytics/getMetadataVersion`; **never read** |
| Table columns | `columns-v1-{TABLE}.json` | `v1` is hardcoded; no metadata version |
| Program catalog | `api-programs-v1.json` | `v1` hardcoded |
| Program metadata version | `program-version.json` | written; **never read** |
| Transactions | `transactions-v1-{PROGRAM}.json` | `v1` hardcoded; no metadata version |

Sources: [table cache paths][code-table-cache-paths], [column cache][code-column-cache], [program cache][code-program-cache], [transaction cache][code-transaction-cache]. The version files are only written by `download_table_cache`/`download_program_cache` ([code-table-download], [code-program-download]); a repository-wide search shows no read of `version.json` or `program-version.json`.

The ION configuration is separate: the selected `.ionapi` path is saved in `app_config_dir()/ionapi-connection.json`, and the SSO webview profile in `app_local_data_dir()/ionapi-auth-profile` ([ionapi_prototype.rs][code-config-paths]).

### 4.2 Tenant isolation

- The cache key is **only** `tenant` (`ti`). The `.ionapi` `iu` field is the ION API base URL "for this tenant/environment" ([Infor .ionapi][infor-ionapi]); two environments using the same `ti` but different `iu` would share a cache directory. The path should include both host and tenant.
- `tenant` is used raw as a path segment. `parse_ionapi` checks only that `ti` is non-empty; it does not validate path characters ([ionapi_prototype.rs][code-parse-ionapi], [code-cache-dir]). An administrator-provided file with `ti` containing separators or `..` could escape the intended cache root.
- The UI does not fully clear tenant state when changing `.ionapi`: `chooseIonapi()` updates the summary/connection but leaves `tables`, `tableColumns`, and `metadataFields` intact, while `forgetIonapi()` explicitly clears them ([page.svelte choose][code-page-choose], [page.svelte forget][code-page-forget]). Switching tenants via "Change .ionapi file" can therefore display the previous tenant's table/field metadata.
- Nothing in the cache key records company/division or language. Table columns hardcode `langId=GB`; MI metadata does not pass `LNCD` ([ionapi_prototype.rs][code-column-fetch], [code-mi-metadata-call]). Descriptions, and possibly tenant-aware metadata, can be mixed across users. Company/division variation is unverified.

### 4.3 Versioning and refresh

- `ensure_table_cache_available` and `ensure_program_cache_available` only check whether the JSON file exists. They return it when `refresh` is false, regardless of `version.json` or age ([code-table-ensure], [code-program-ensure]).
- `prototype_table_columns` and `prototype_m3_program_transactions` do the same for per-table/per-program caches ([code-columns-command], [code-transactions-command]).
- Refresh is only a boolean passed from the UI; there is no TTL, scheduled refresh, ETag/conditional request, or background validation. A fixpack, metadata update, or MRS001 change can leave validation using stale metadata indefinitely.
- Refresh is per catalog or per table. There is no atomic snapshot spanning tables, programs, and columns, so one refresh can leave a mixed set of metadata versions.
- Version values are stored as raw response bytes, not a normalized token. If they are compared later, normalize XML/JSON and encoding first so the same version hashes identically.
- There is no cache envelope: no `schema_version`, `fetched_at`, source URL, metadata version, content hash, tenant/host assertion, or parser version. If the parser changes or the cache is truncated, the only recovery is a manual refresh error path.

### 4.4 Offline behavior

- Table catalog, table columns, programs, and transactions can be read from disk without a bearer token because the cache existence check happens before `current_context()` ([code-table-ensure], [code-columns-command], [code-program-ensure], [code-transactions-command]).
- But all of them first call `current_config()`, so a selected/restored `.ionapi` file is still required. If the remembered file is missing, `prototype_restore_ionapi` clears the saved path and errors; cached metadata is not independently browsable ([code-restore]).
- **MI transaction field metadata has no cache at all.** `prototype_m3_transaction_metadata` calls `current_context()` immediately and always fetches over the network; the UI additionally gates the MI metadata panel on `ionAuthReady` ([code-mi-metadata-call], [code-page-mi-gate]). Offline MI validation is therefore absent today, despite the README claim ([README metadata section][code-readme-metadata]).
- The README says program/table catalogs are stored "per tenant and metadata version" and that cached tables/columns work offline ([README metadata section][code-readme-metadata]). The offline part is partly true for MDP data, subject to the `.ionapi` dependency; the "metadata version" part is not implemented because the version files are never read.

### 4.5 Failure modes in the current path

1. **Output-vs-input contract:** the backend default `TRTP=O` and the UI default Output mean a user can load the output layout and believe it is the mapping contract. Input-only fields are then reported as unknown; output-only fields are accepted as inputs.
2. **Required flags are discarded:** `LstAdtFieldInf` is requested with `returncols=FLNM,TYPE,LENG,FLDS`; `MAND` is not in the response ([code-mi-metadata-call]). Validation keeps using static template `required`.
3. **Decimals/date rules are absent:** `FLDP` is not requested, and the metadata model has no decimals/date semantics. Numeric scale and `yyyyMMdd` input errors cannot be validated from live metadata.
4. **Stale caches:** metadata versions are written but never compared; a cache can survive an M3 upgrade or an MRS001 change forever unless a user clicks refresh.
5. **No offline MI validation:** the one metadata layer needed for mapping has no persisted snapshot and is gated behind live SSO.
6. **Tenant/environment collision:** cache key omits ION host/environment and uses raw `ti` as a path; switching `.ionapi` does not clear the table/field panels.
7. **XML/JSON negotiation:** MDP docs say responses are XML and JSON, but the client sends `Accept: application/json` and `parse_json_cache` explicitly rejects XML ([code-http-accept], [code-json-cache]). If the tenant returns XML, catalog loading fails with an XML-specific error.
8. **Heuristic column parsing:** `parse_table_column_rows` guesses among `columnName`, `fieldName`, `column`, then guesses type/length/decimals/keyCount keys. It does not capture a required flag (the documented required flag belongs to `analytics/getTableColumns`, which this code does not call), and it can silently omit columns or read nested objects ([code-column-parser]).
9. **Catalog source mismatch:** the code uses `les/getTables` and filters `Category=MF`/`Component=MVX`, while the docs distinguish `analytics/getTables` (standard MVX tables) and `les/getTables` (all tables) ([code-table-parser], [Infor MDP metadata][infor-mdp-metadata], [Infor MDP table metadata][infor-mdp-table-metadata]). Only master-file tables are retained, so other physical tables are not browsable. The README also cites `analytics/getTableColumns`, but the code calls `les/getColumnsUsedByTable` ([README metadata section][code-readme-metadata], [code-column-fetch]).
10. **Truncation risk:** MI field metadata is capped at `maxrecs=500` and transaction lists at `maxrecs=1000` ([code-mi-metadata-call], [code-transaction-fetch]); there is no pagination or completeness check. A large/custom layout can be silently truncated.
11. **Lost MI error detail:** `ionapi_get_bytes` returns generic HTTP errors and does not parse structured MI error bodies for metadata calls ([code-ion-get-bytes]); a 400 with `errorCode`/`errorField` becomes "ION API request failed with HTTP 400".
12. **Non-atomic writes:** table, column, program, and transaction JSON are written directly to their final paths; no temp+rename or lock ([code-table-download], [code-column-fetch], [code-program-download], [code-transactions-command]). A crash or concurrent refresh can leave a corrupt cache.
13. **No snapshot identity in validation output:** `Issue`/`Inspection` carry severity/kind/row/field/message but no metadata snapshot ID or version ([model.rs][code-model]). A validated export cannot be reproduced against the metadata that produced it.
14. **Unverified endpoint shapes:** tests use synthetic JSON (`cargo test` fixtures) and there is no captured live metadata response; the ION results doc verifies only `MNS150MI/GetUserData` and lists the next step as a data list transaction, not metadata ([tests][code-tests], [ION results][code-ion-results]). The metadata parsers are therefore unproven against the target tenant.

## 5. Recommended contract

This is a contract recommendation, not a decision on blocking behavior.

### 5.1 Snapshot shape

Persist one immutable snapshot per metadata scope. A minimal envelope:

```json
{
  "schema_version": 1,
  "kind": "mi_input_fields",
  "source": {
    "ion_host": "https://mingle-ionapi.inforcloudsuite.com",
    "tenant": "TENANT_DEV",
    "program": "MMS200MI",
    "transaction": "AddItmBasic",
    "trtp": "I",
    "language": "GB"
  },
  "source_version": {
    "vers": null,
    "change_date": null,
    "change_no": null,
    "mdp_metadata_version": null
  },
  "content_hash": "sha256:...",
  "fetched_at": "2026-11-28T00:00:00Z",
  "fields": [
    {
      "name": "ITNO",
      "type": "A",
      "length": 15,
      "decimals": 0,
      "mandatory": true,
      "table": "MITMAS",
      "length_in_table": "15",
      "from_position": 1,
      "to_position": 15
    }
  ]
}
```

`kind` should distinguish `mi_input_fields`, `mi_output_fields`, `mi_transactions`, `mdp_tables`, `mdp_table_columns`, and `mdp_programs`. `content_hash` is a hash of the canonical payload and is the fallback identity when no trustworthy source version exists.

### 5.2 Cache key and layout

- Key on `ion_host + tenant + kind + schema_version` plus dimensions: `program/transaction/trtp/language` for MI fields, `program/language` for transactions, `table/component/language` for columns.
- Include `company`/`division` if a live probe shows metadata differs by them; until then, store them in the snapshot and refuse to mix snapshots with different values.
- Encode or hash path components; do not use raw tenant/program/table strings as directory names. Keep a per-host/per-tenant manifest so offline browsing does not depend on a `.ionapi` file.
- Use the MDP `analytics/getMetadataVersion` for MDP catalog snapshots. For MI snapshots, use the transaction change fields or `content_hash`; do not use the MDP version.
- Bump `schema_version` when the parser or field model changes. Old snapshots remain readable/attributable but are marked incompatible.

### 5.3 Read, refresh, and offline rules

- On a cached read, parse the envelope, verify schema and tenant/host, and surface `fetched_at`/version/hash. A cached read must not require a bearer token.
- On a live connection, fetch the MDP metadata version first; if it matches the cached catalog version, reuse it, otherwise refresh. For MI, fetch the input layout and compare `content_hash`/change fields; update the snapshot only if it changed.
- Offline, use the last snapshot and label it as cached, with its age and version. Do not silently fall back to a different tenant or a different metadata version.
- Refresh only on explicit user action or on reconnect/version mismatch. A TTL can be added as an advisory freshness signal, but should not delete the only offline snapshot; the #8 decision can choose whether stale metadata blocks.
- Write atomically (temp file + rename) with a per-key lock; verify JSON/schema before publishing. Corrupt cache should fall back to the previous good snapshot or a clear "refresh required" state, not a parse error.
- Capture the metadata snapshot ID/hash in validation results, issue records, and migration provenance so a later run can reproduce the same rule set.

### 5.4 Field comparison rules

- Treat `LstFields` as the baseline transaction contract and `LstAdtFieldInf` as enrichment (`FLDP`, `LNTH`, `FILE`, `VMAP`, positions). If the two disagree, record a metadata-source issue instead of silently choosing one.
- Compare only against the MI input layout for the exact `program + transaction + TRTP=I`.
- Validate exact names after trim/uppercase; report unknown and missing fields separately.
- Use MI `MAND` for required; after defaults, report "defaulted" separately from "provided".
- Use MI `TYPE` (A/N/D) and `LENG`/`FLDP`; do not substitute MDP table length/required. Validate numeric syntax/scale and M3 date format before sending.
- Treat MDP table/column lookups as a cross-check of `FILE`/`LNTH`/keys. A mismatch is a metadata-context warning, not an MI acceptance rule.
- Treat output layout as a separate contract (`TRTP=O`); never use it to validate inputs.

## 6. Unknowns / verification needed

1. **MAND encoding:** confirm `1/0` vs `Y/N` and whether blank means not mandatory, for both `LstFields` and `LstAdtFieldInf`.
2. **Completeness of `LstFields` vs `LstAdtFieldInf`:** confirm whether `LstFields` returns every input/output field and whether `LstAdtFieldInf` adds all extra constraints; compare against MRS003 for each curated target.
3. **Type code set:** confirm whether `TYPE` ever returns `D` for date fields, or dates are reported as A/N; verify the actual date/numeric format rules for the target tenant.
4. **Length semantics:** confirm character vs byte/position counting for non-ASCII A fields; confirm whether `LENG` for N includes sign/decimal and how `FLDP` is reported.
5. **Company/division/language variation:** test the same transaction with different `CONO`/`DIVI`/`LNCD`; determine whether metadata or descriptions differ and whether the cache key needs those dimensions.
6. **Tenant ID uniqueness:** determine whether the same `ti` can appear on different `iu` hosts/environments; regardless, cache by host+tenant.
7. **MI metadata version:** determine whether any MRS001MI transaction exposes a version that changes when fields change; otherwise use content hashes. Confirm whether MDP's `getMetadataVersion` changes for MI layout changes (expected: no).
8. **MDP JSON schema:** capture real `analytics/getMetadataVersion`, `analytics/getTables`, `analytics/getTableColumns`, `les/getTables`, `les/getPrograms`, and `les/getColumnsUsedByTable` responses; confirm exact keys, XML/JSON negotiation, and the table `required` flag location.
9. **Route support:** confirm the production ION route for MDP (`M3/mdprest/...`) and that the Authorized App is allowed to call it; the current code uses this route but the fetched Infor pages only state that MDP is called through ION API.
10. **Pagination/limits:** test `maxrecs=500` for field layouts and `maxrecs=1000` for transaction lists; establish the correct completeness check/paging behavior.
11. **Swagger option:** the Swagger endpoint `m3api-rest/swagger/{MIProgram}` is documented as a JSON Swagger source for MI programs ([Infor Swagger note][infor-swagger]); verify whether it is reachable through ION API and whether it carries required/length/type, which could be a cleaner machine-readable contract than `LstAdtFieldInf`.
12. **Offline UX:** decide whether cached metadata remains readable with no `.ionapi` file at all, or whether the last connection identity must be retained; #8 owns blocking behavior.

## 7. Sources

**Infor documentation (primary)**

- [Infor API metadata (MRS001/MRS002/MRS003)][infor-api-metadata]
- [Infor MDP overview][infor-mdp-overview]
- [Infor MDP REST APIs][infor-mdp-rest-apis]
- [Infor MDP table metadata][infor-mdp-table-metadata]
- [Infor MDP metadata (LES endpoints)][infor-mdp-metadata]
- [Infor MDP update after fixpacks/components][infor-mdp-update]
- [Infor M3 API Repository metadata][infor-api-repository]
- [Infor refreshing M3 API information][infor-api-refresh]
- [Infor comparing M3 BE MI API changes][infor-compare]
- [Infor upload widget metadata transactions][infor-upload-widget]
- [Infor user-defined API transactions][infor-user-defined-apis]
- [Infor MRS003 input mandatory example][infor-mrs003-example]
- [Infor ION API download file properties][infor-ionapi]
- [Infor ION API route format `host/Tenant/M3/m3api-rest/v2/execute`][infor-ion-route]
- [Infor MI Swagger endpoint note][infor-swagger]

**Infor first-party source**

- [Odin SDK MI runtime, pinned commit][odin-runtime]: v2 does not support the `metadata` flag and fetches `LstAdtFieldInf` separately; metadata request is output-only (`TRTP=O`).
- [Odin metadata type mapping][odin-metadata-types] and [MIRecord date/number format][odin-mirecord].
- Local summary: [`docs/m3-h5-sdk-api-research.md`](../../m3-h5-sdk-api-research.md).

**Corroborating generated client (not an Infor manual)**

- [M3H5 `LstFieldsResponse`][m3h5-lstFields] and [`LstAdtFieldInfResponse`][m3h5-lstAdtFieldInf].
- [M3H5 `LstTransactionsResponse`][m3h5-lsttransactions].

**Repository code and docs (pinned to `origin/main@5e1b15b`)**

- `src-tauri/src/ionapi_prototype.rs`: MI metadata call, cache paths, parsers, commands, tests.
- `src/routes/+page.svelte`: metadata browser, default field set, tenant-switch state.
- `README.md`: metadata/offline claims.
- `docs/ionapi-connection-results.md`: only `MNS150MI/GetUserData` verified.
- `app/core/targets.py`, `app/core/validate.py`, `app/core/mapping.py`, `app/core/session.py`: static template validation path.
- `tools/build_templates.py`, `templates/*.json`: template provenance and field facts.

[infor-api-metadata]: https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/xoq1599470000802.html
[infor-mdp-overview]: https://docs.infor.com/m3core/2026.11/en-us/useradminlib_cloud/m3coretechug_cloud/xaj1505383720218.html
[infor-mdp-rest-apis]: https://docs.infor.com/m3core/2026.11/en-us/useradminlib_cloud/m3coretechug_cloud/nqq1593160898340.html
[infor-mdp-table-metadata]: https://docs.infor.com/m3core/2026.11/en-us/useradminlib_cloud/m3coretechug_cloud/vya1594968458474.html
[infor-mdp-metadata]: https://docs.infor.com/m3core/2026.11/en-us/useradminlib_cloud/m3coretechug_cloud/yop1594966451321.html
[infor-mdp-update]: https://docs.infor.com/m3coretech/13.4.1/en-us/useradminlib_on-premises/mdpag/wab1493403150417.html
[infor-api-repository]: https://docs.infor.com/m3coretech/13.4.x/en-us/m3coretechopolh/m3befndag/icj1576017236547.html
[infor-api-refresh]: https://docs.infor.com/m3coretech/13.4.x/en-us/m3coretechopolh/m3befndag/rsm1576017236676.html
[infor-compare]: https://docs.infor.com/m3core/2026.10/en-us/useradminlib_cloud/m3coretechug_cloud/das3775339453596.html
[infor-upload-widget]: https://docs.infor.com/m3core/2026.10/en-us/useradminlib_cloud/industry_content_fashion/oyv1666686969040.html
[infor-user-defined-apis]: https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/gub1592201251431.html
[infor-mrs003-example]: https://docs.infor.com/m3udi/16.x/en-us/m3beud/scexechs/ait1567530462029.html
[infor-ionapi]: https://docs.infor.com/crm/9.4.x/en-us/webclient/upi1639111995644.html
[infor-ion-route]: https://docs.infor.com/m3core/2026.10/en-us/useradminlib_cloud/industry_content_fashion/pll1774505399852.html
[infor-swagger]: https://docs.infor.com/m3coretech/13.4.x/en-us/m3coretechopolh/m3coretechrn/nxl1576017069631.html

[odin-runtime]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L511-L723
[odin-metadata-types]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L276-L308
[odin-mirecord]: https://github.com/infor-cloud/m3-h5-sdk/blob/6a89ffca1397e13850900405091df82bc76aad2b/m3-odin/projects/infor-up/m3-odin/src/lib/mi/runtime.ts#L35-L120

[m3h5-lstFields]: https://github.com/GaryWayneSmith/M3H5/blob/62f027a9ceaa027138bb193aaffb1745c3f5c6fd/M3H5Lib.Api/MRS001MI/LstFieldsResponse.cs
[m3h5-lstAdtFieldInf]: https://github.com/GaryWayneSmith/M3H5/blob/62f027a9ceaa027138bb193aaffb1745c3f5c6fd/M3H5Lib.Api/MRS001MI/LstAdtFieldInfResponse.cs
[m3h5-lsttransactions]: https://github.com/GaryWayneSmith/M3H5/blob/62f027a9ceaa027138bb193aaffb1745c3f5c6fd/M3H5Lib.Api/MRS001MI/LstTransactionsResponse.cs

[code-mi-metadata-struct]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L68-L74
[code-page-metadata-type]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src/routes/+page.svelte#L41-L66
[code-page-field-set-select]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src/routes/+page.svelte#L506-L510
[code-page-choose]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src/routes/+page.svelte#L184-L202
[code-page-forget]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src/routes/+page.svelte#L359-L386
[code-page-mi-gate]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src/routes/+page.svelte#L466-L476
[code-mi-metadata-call]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L495-L544
[code-transaction-parser]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L990-L1045
[code-transaction-fetch]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L1047-L1061
[code-transactions-command]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L1063-L1091
[code-cache-dir]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L786-L796
[code-table-cache-paths]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L805-L810
[code-table-download]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L812-L840
[code-table-ensure]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L842-L855
[code-column-cache]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L871-L880
[code-column-fetch]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L882-L918
[code-columns-command]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L882-L903
[code-program-cache]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L920-L925
[code-program-download]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L927-L948
[code-program-ensure]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L950-L963
[code-transaction-cache]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L979-L988
[code-parse-ionapi]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L114-L153
[code-config-paths]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L155-L215
[code-restore]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L1111-L1134
[code-http-accept]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L454-L487
[code-ion-get-bytes]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L454-L492
[code-json-cache]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L596-L604
[code-table-parser]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L655-L706
[code-column-parser]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L745-L784
[code-tests]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/ionapi_prototype.rs#L1370-L1413
[code-readme-metadata]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/README.md#L93-L107
[code-ion-results]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/docs/ionapi-connection-results.md#L1-L59
[code-targets]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/app/core/targets.py#L22-L61
[code-session]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/app/core/session.py#L68-L133
[code-validate]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/app/core/validate.py#L35-L125
[code-mapping]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/app/core/mapping.py#L21-L51
[code-build-templates]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/tools/build_templates.py#L12-L58
[code-template-mms200]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/templates/MMS200_Basic.json#L16-L72
[code-model]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/src-tauri/src/model.rs#L32-L50
[local-mms200-reference]: https://github.com/msbuk1/M3DataCleanser/blob/5e1b15b/docs/MMS200MI%20%E2%80%94%20API%20Reference.md#L1-L12
