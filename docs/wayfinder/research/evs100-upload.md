# EVS100 load-file handoff through ION API

**Date:** 2026-11-28

**Ticket:** [#2](https://github.com/msbuk1/M3DataCleanser/issues/2)

**Scope:** CloudSuite M3 release 1, using an ION API Authorized App and the curated MMS200 / CRS610 / CRS620 / PDS001 targets.

**Status:** research complete. The file-upload path is verified. API-triggered EVS100 execution is metadata-evidenced but not publicly documented, so it needs tenant verification before the product promises it.

## Executive answer

**Verified:** M3 Data Import (EVS100) reads files from the `FileImport` directory under the M3 file-transfer area. The supported CloudSuite upload path is the M3 Business Engine Files REST API exposed through ION API:

```text
POST https://{ionapi-host}/{tenant}/M3/foundation-rest/file-management/v1/file/FileImport/{filename}
Authorization: Bearer {token}
```

`POST` creates a new file and fails with `409` if it already exists. `PUT` replaces an existing file. `GET .../files/FileImport` lists the directory, and `DELETE .../file/FileImport/{filename}` removes a file. The API's root is the `MvxFileTransfer` folder. ([BE files][be-files], [File API root][file-api-root], [Upload][file-api-upload], [List][file-api-list])

**Verified:** EVS100 accepts UTF-8 `.csv` and `.xlsx` files. A CSV filename determines the API/transaction, and its header must be the transaction's exact input-field names. The filename format is `<FreeName>-<MIProgram>.<Transaction>.csv`, for example `NewCustomers-CRS610MI.Add.csv`. XLSX uses the Smart Data workbook format, where the first sheet selects one or more API/function transactions and later sheets carry the data. ([M3 Data Import][evs100])

**Verified:** The documented execution path is manual: open EVS100, select the file, and choose related option 20=`Import`. EVS101 handles CSV and EVS102 handles XLSX; both run in the M3 job queue. The app can therefore always make the file available and hand the user off to EVS100. ([M3 Data Import][evs100])

**Metadata-evidenced, not publicly documented:** M3 16.0 API metadata includes `EVS100MI` with transactions `ImportFile` (input `FNAM`, the file name) and `LstFiles` (lists files from `FileImport` in `MvxFileTransfer`). A third-party XtendM3 sample calls `EVS100MI/ImportFile` with a bare filename after creating it in `FileImport`. This is a credible API trigger, but the public M3 Data Import page does not mention it. It must be confirmed in the target tenant's MRS001/MRS002 and tested before release. ([EVS100MI metadata][evs100mi-spec], [MI catalog][evs100mi-catalog], [XtendM3 sample][evs100mi-sample], [API metadata][api-metadata])

**Recommendation:** Release 1 should promise **prepare + upload + guided handoff to EVS100**, not a fully automated load. Ship CSV per curated target, add optional API-triggered import only behind an administrator-enabled capability after a tenant pilot, and do not claim row-level completion confirmation until a supported status source is found. Details in §7.

---

## 1. What EVS100 accepts

### 1.1 Supported formats and limits

| Item | Verified requirement | Source |
|---|---|---|
| CSV | `.csv`, UTF-8 encoded text | [M3 Data Import][evs100] |
| Excel | `.xlsx` only, "Microsoft Excel files in XML format" | [M3 Data Import][evs100] |
| Filename length | Infor recommends ≤50 characters including extension for CSV and ≤30 for Excel, so error logs are generated correctly | [M3 Data Import][evs100] |
| Encoding | UTF-8 for CSV | [M3 Data Import][evs100] |
| Dates | `yyyymmdd` only | [M3 Data Import][evs100] |
| Decimals | Decimal point `.` | [M3 Data Import][evs100] |
| Thousands separators | Not supported | [M3 Data Import][evs100] |
| Scripts in XLSX | Not supported | [M3 Data Import][evs100] |
| Field formatting (XLSX) | Text or numeric only | [M3 Data Import][evs100] |

### 1.2 CSV contract

**Verified:**

- The filename carries the routing: `<FreeName>-<MIProgram>.<Transaction>.csv`. Example: `NewCustomers-CRS610MI.Add.csv`.
- Function programs use `<FreeName>-<FncProgram>.<pList>.<MaintainMode>.csv`. Example: `Test-MMS015Fnc.INmaintain.ADD.csv`.
- The first line must contain the transaction input-field names.
- Only the required fields need to be present, but every line must have the same number of separators; empty columns must still exist.
- The only supported separators are comma (`,`) and semicolon (`;`).
- Dates are `yyyymmdd`; decimals use `.`; no thousands separators.

([M3 Data Import][evs100])

**Unknown:** Infor does not document CSV quoting or escaping. A value containing the chosen separator may break the row. Until tested, treat separator characters in values as validation errors or choose a separator that does not occur in the data. Do not assume RFC 4180 quoting is honored.

**Unknown:** BOM/no-BOM and line-ending behavior are not specified. Use UTF-8 without BOM initially and verify with a real EVS100 run.

### 1.3 XLSX contract

**Verified:**

- The filename is free because the workbook itself names the API/function program and transaction.
- At least two worksheets are required.
- Row 1 of the first worksheet has the headers `Worksheet`, `Description`, `Data`; entries start at row 2. Entries look like `API_MMS200MI_AddItmBasic` or `FNC_MMS015Fnc_INmaintain_ADD`.
- In the `Data` column, `x` means active, `-` means that tab cannot be processed, and a blank character stops processing from that point.
- Each data worksheet has `MESSAGE` in A1, field names from B1, descriptions in row 2, `yes`/`no` processing flags in row 3, and data from row 4.
- More worksheets can name more APIs, so one workbook can sequence multiple imports.

([M3 Data Import][evs100])

The Infor presentation also describes EVS100 as supporting CSV and Excel, with "Excel manages sequence of import". ([Infor CFT presentation][cft-retention])

### 1.4 CSV or multi-sheet XLSX for this product?

**Verified:** Infor documents both and states no preference.

**Recommendation:** Use **CSV per target** for release 1.

- CSV is one transaction per file, which matches the current migration-set/export model: one load file per target, imported in a defined order.
- CSV is easier to generate deterministically from the existing Rust/Polars export path and easier to diff/audit.
- XLSX adds a second, more fragile format: control sheet, per-sheet headers, processing flags, and Excel data typing. It also enforces a tighter 30-character filename recommendation.
- Multi-sheet XLSX is useful later if customers want a single workbook that sequences several targets. Treat that as a post-release-1 convenience, not the base contract.

---

## 2. Where the file must land

**Verified:** Source files must be placed on the M3 File Transfer Disk in the `FileImport` directory. EVS100 lists every available file in that directory. ([M3 Data Import][evs100])

**Verified:** The M3 Business Engine Files API uses `MvxFileTransfer` as its root. Paths passed to the API are relative to that root. ([File API root][file-api-root])

Therefore the logical destination is:

```text
MvxFileTransfer/FileImport/{filename}
```

and the API path is:

```text
/file/FileImport/{filename}
```

**Metadata-evidenced:** `EVS100MI/LstFiles` is described as "List files from FileImport directory in MvxFileTransfer". It returns `FNAM` (file name), `LMDT` (change date), `LMTM` (change time), `FIET` (file type), and `FLSI` (size in KB). ([EVS100MI metadata][evs100mi-spec])

Do not invent a different folder, and do not place non-CSV/XLSX files in `FileImport`; EVS100 lists all files there and chooses the import program by extension. Use a product-specific filename prefix so the app and users can distinguish its files from other EVS100 files in the same directory. ([M3 Data Import][evs100])

---

## 3. ION API upload path

### 3.1 Endpoint and operations

Base URL pattern:

```text
https://{ionapi-host}/{tenant}/M3/foundation-rest/file-management/v1
```

The tenant-specific host and tenant segment come from the ION API configuration. Infor's ION API documentation shows the same `/{tenant}/M3/...` shape for M3 REST APIs. ([ION URL example][ion-url-example])

Infor's release material dates Business Engine Files access via ION API to 2023.11 (KB 2309150). Confirm the endpoint is available in the tenant's M3 release before designing the flow. ([Infor presentation][cft-retention])

| Operation | HTTP | Path | Semantics | Success | Important failures |
|---|---|---|---|---|---|
| List files | `GET` | `/files/FileImport` | List files and metadata under the folder | `200` with array of `filename`, `lastModified`, `length` | `400` invalid path, `403` forbidden, `404` not found, `429`, `500`, `503` |
| Download file | `GET` | `/file/FileImport/{filename}` | Download bytes | `200` `application/octet-stream` | `400`, `403`, `404`, `429`, `500`, `503` |
| Upload new file | `POST` | `/file/FileImport/{filename}` | Create a file; **fails if it exists** | `201` | `400`, `403`, `409` file exists, `429`, `500`, `503` |
| Upload/replace | `PUT` | `/file/FileImport/{filename}` | Create or **replace** a file | `201` | `400`, `403`, `429`, `500`, `503` |
| Delete file | `DELETE` | `/file/FileImport/{filename}` | Delete a file | `204` | `400`, `403`, `404`, `429`, `500`, `503` |

Source: [File API root][file-api-root], [List][file-api-list], [Upload][file-api-upload], [Replace][file-api-replace], [Delete][file-api-delete].

**Verified:** The upload contract uses a path-named file and content type `*/*`; the documentation does not define a multipart form field. Send the file bytes as the request body. Treat the exact body framing as something to verify with a small test upload; do not assume a multipart field name.

**Verified:** `POST` is deliberately non-destructive: it returns `409` if the filename already exists. `PUT` replaces. This gives the app a clear choice between "never overwrite evidence" and "replace a known draft". ([Upload][file-api-upload], [Replace][file-api-replace])

### 3.2 Authentication and permissions

**Authentication**

- Create an ION API Authorized App of type **Backend Service** with **Client Credentials** grant, then download the `.ionapi` credentials with a service account. ([Backend service app][backend-app])
- The service account is associated with an M3 user; M3 MI calls run as that user, with that user's company/division access and authority. ([API Security][api-security], [Backend service app][backend-app])
- If OAuth scopes are enforced, assign the required scope to both the authorized app and the service account, include it in the token request, then enable enforcement. Backend apps are exempt by default unless scopes are enforced. ([OAuth scopes][scopes])
- Store the `.ionapi` secret outside source control and outside logs, in Windows Credential Manager or an equivalent protected store. Do not copy the current browser-cookie prototype into production. ([Local plan][local-plan])

**M3 file permissions**

- `M3BE-FileAdmin` is required to view, download, upload, and delete files and create folders in `MvxFileTransfer`. ([BE files][be-files])
- `M3BE-FileViewer` is required only to view and download. ([BE files][be-files])

**Important risk:** the documented role covers the whole `MvxFileTransfer` root, not just `FileImport`. The file API also uses `MvxFileTransfer` as its root. A credential with `M3BE-FileAdmin` can therefore manage other transfer files such as ad-hoc reports, EVS100 input files, and GLS850 FIM files. Use a dedicated integration user, restrict who can obtain the credential, monitor its use, and do not treat this as a narrowly scoped `FileImport` permission. ([BE files][be-files], [File API root][file-api-root], [Infor presentation][cft-retention])

**M3 API permissions for EVS100MI**

If M3 API security is enabled, the M3 user must also be authorized for the `EVS100MI` transactions. There are two documented models:

- **Authorization by transaction** in `Function. Connect API Authorization` (SES005). When `API security` in MNS090 is set to `1`, users not entered in SES005 are denied. Grant only `EVS100MI` `ImportFile` / `LstFiles` and the target MI transactions that EVS100 will invoke (for example the selected `MMS200MI` or `CRS610MI` transaction); avoid `*ALL`.
- **Authorization by roles** in `Function. Connect Authorization by Role` (SES400) plus `API Transaction. Connect Security Option` (SES405). When `API security` in MNS090 is set to `2`, a transaction with a blank security option, or one missing from SES405, is denied.

([API Security][api-security])

**Unknown:** The public M3 Data Import page does not state which M3 authorization objects control the `foundation-rest/file-management` endpoint itself. The `M3BE-FileAdmin` / `M3BE-FileViewer` roles are documented for the Business Engine Files tool that manages the same folder. Verify that the API enforces those roles in the tenant; test upload with a user that has only `M3BE-FileViewer` and confirm it is denied.

### 3.3 Size and timeout limits

**Verified:** ION API Gateway has no payload limit by default, but buffered policies cap the payload at 10 MB. The default target timeout is 1 minute and can be extended to 5 minutes. ([API Gateway limits][gateway-limits], [Time-outs][gateway-timeouts])

**Verified:** Neither the file-management API contract nor the M3 Data Import page documents a maximum file size or maximum row count. ([File API root][file-api-root], [M3 Data Import][evs100])

**Recommendation:** Treat 10 MB as the safe release-1 ceiling and test 5 MB, 10 MB, and a deliberately larger file in the tenant. If a CSV exceeds the ceiling, split it into multiple files with unique names; each file is a separate import transaction. Do not assume the gateway or M3 will chunk automatically. If large files are required, ask the administrator to extend the target timeout; do not rely on the 1-minute default. Record the measured limit in the tenant profile.

---

## 4. Triggering EVS100

### 4.1 Documented path: manual

**Verified:** Open `M3 Data Import. Open` (EVS100), select the file, and choose related option 20=`Import`. EVS101 (CSV) or EVS102 (XLSX) is selected by extension. The programs are assigned to the M3 job queue and run in the background. ([M3 Data Import][evs100])

### 4.2 API path: `EVS100MI/ImportFile`

**Metadata-evidenced:**

- M3 16.0 generated MI metadata lists `EVS100MI` ("Manages the File importing") with 12 transactions, including `ImportFile`, `LstFiles`, and `GetImportTempl`. ([EVS100MI metadata][evs100mi-spec], [MI catalog][evs100mi-catalog])
- `ImportFile` is a `GET` transaction with one required input, `FNAM`, described as `File name(60)`. Its output `records` array is empty; the caller gets the standard M3 API envelope (`nrOfSuccessfullTransactions`, `nrOfFailedTransactions`, `wasTerminated`, `errorCode`, `errorMessage`, `errorType`, `errorField`, `bulkJobId`). ([EVS100MI metadata][evs100mi-spec])
- A third-party XtendM3 sample creates the CSV in `FileImport`, then calls `EVS100MI` `ImportFile` with `["FNAM": logFileName]`. This corroborates that `FNAM` is a bare filename, not a full path. ([XtendM3 sample][evs100mi-sample])

The call would look like:

```http
GET https://{ionapi-host}/{tenant}/M3/m3api-rest/v2/execute/EVS100MI/ImportFile?FNAM={filename}&cono={company}&divi={division}
Authorization: Bearer {token}
Accept: application/json
```

**Inferred, not documented:** Because EVS101/EVS102 run in the background, a successful `ImportFile` response means the request was accepted, not that the rows loaded. The mirrored catalog lists no completion or row-result transaction. Do not treat `nrOfSuccessfullTransactions=1` as "import succeeded". As with other M3 MI calls, HTTP `200` can still contain an MI failure; check `nrOfFailedTransactions`, `wasTerminated`, `errorCode`, and `errorMessage`, not just the HTTP status.

**Important:** the public M3 Data Import page documents only the manual EVS100 option 20 and does not mention `EVS100MI`. The transaction is visible in generated API metadata, but it is not a publicly documented product contract. Confirm it in the target tenant's `MI Repository. Open` (MRS001) and `MI Transaction. Open` (MRS002), including whether the transaction is active and what its input-field length/mandatory rules are. ([API metadata][api-metadata], [MRS001][mrs001])

### 4.3 Product options

| Option | What it promises | Risk | Recommendation |
|---|---|---|---|
| A. Manual handoff | App uploads; user runs EVS100 option 20 | Lowest risk, but not "one-click" | Release-1 default |
| B. Assisted trigger | App uploads and calls `EVS100MI/ImportFile` after user confirmation | Depends on undocumented MI and async behavior | Pilot behind an administrator flag |
| C. Automatic trigger | App uploads and triggers without confirmation | Duplicate/incorrect loads; no completion signal | Do not ship in release 1 |

---

## 5. Confirmation, status, and audit evidence

### 5.1 What can be confirmed

| Evidence | How to obtain | What it proves | Caveat |
|---|---|---|---|
| Upload accepted | HTTP `201` from `POST`/`PUT` | M3 accepted the bytes at the requested path | No response body; confirm with a list call |
| File present | `GET /files/FileImport` and match `FNAM`; pass the optional `FNAM` filter to `EVS100MI/LstFiles` to avoid paging a busy directory | File exists; gives `lastModified`, `length` | `FLSI` is KB, not bytes |
| File identity | Local SHA-256 before upload; optionally download via `GET /file/FileImport/{filename}` and hash | Same bytes were stored | Downloads consume bandwidth; no server-side hash field |
| Import request accepted | `EVS100MI/ImportFile` response: `nrOfFailedTransactions=0`, `wasTerminated=false`, `bulkJobId` | M3 accepted the import request | Not row-level success |
| Import log | `M3 Data Import Log. Open` (EVS110): API program/transaction, start/end, processed/failed lines, failed lines, error log file | Row-level history | UI only; no documented API found |
| Job history | `Job. Display History` (MNS320); queue setup in MNS310 | EVS101/EVS102 job execution | UI; job status is not the same as business success |
| Application message | `Application Message. Open` (CRS420), message type `012` | Read/processed/failed counts | Requires message type 012 active in CRS424 |
| Pulse/execution report | Infor Inbox / job log | Severe errors and completion report | Requires `ProcessPulseAlert` BOD active in the BOD Processor |
| Result file | Result file described by the M3 Data Import page | Failed rows with original input, reusable after correction | Location/naming not documented; successful rows excluded |

Sources: [File API][file-api-root], [EVS100MI metadata][evs100mi-spec], [M3 Data Import][evs100].

**Verified:** A log is created for each data import transaction or per worksheet, including the API program/transaction, start and end date/time, processed lines (successful and failed), failed actual lines, and the error log file. ([M3 Data Import][evs100])

**Verified:** When severe errors occur, a pulse message goes to the Infor Inbox and the job log. When the import finishes, an execution report is sent with a pulse message. The `ProcessPulseAlert` BOD must be active, and message type `012` must be active in `Settings – Application Messages` (CRS424). ([M3 Data Import][evs100])

### 5.2 What cannot be confirmed through a documented API

**Unknown / not found:**

- A documented transaction that returns EVS110/EIMLOG rows or per-file import status.
- A documented completion event or callback from EVS101/EVS102 to the caller.
- A documented location/name for the result file.
- A documented server-side hash or immutable file ID. `LstFiles` exposes name, modified date/time, type, and size, not a hash.

The mirrored M3 16.0 MI catalog lists `EVS100MI` but no `EVS110MI`. That does not prove no such API exists in every version, but it means the product cannot rely on one today. ([MI catalog][evs100mi-catalog])

**Recommendation:** Store an app-side audit record with: tenant, company/division, target, MI program/transaction, original source file hash, generated filename, generated file SHA-256, byte size, upload timestamp, HTTP status, `FNAM`, list-result `lastModified`/`length`, `bulkJobId`, operator, and whether the user ran EVS100 manually or the app triggered it. Do not store bearer tokens or `.ionapi` secrets in this record.

---

## 6. Retention, overwrite, cleanup, and security

### 6.1 Overwrite and duplicate behavior

**Verified:** `POST` fails with `409` if the file exists; `PUT` replaces it; `DELETE` removes it. ([Upload][file-api-upload], [Replace][file-api-replace], [Delete][file-api-delete])

**Recommendation:** Use unique filenames containing a run identifier/timestamp, and use `POST` for normal uploads so an accidental second upload cannot silently replace the first. Reserve `PUT` for an explicit "replace this draft" action. Keep an app-side ledger so the same file is not imported twice; an `Add` transaction is not idempotent.

### 6.2 Retention

**Verified by Infor presentation (2024):** With CFT Cloud Storage, the retention policy is **30 days** for files and **100 days** for log files; exported BE data templates are kept permanently. ([Infor CFT presentation][cft-retention])

**Not verified in the current M3 Data Import page:** The product page does not state a file-retention period and does not document whether EVS100 moves or deletes the source file after import. Current tenant configuration may differ. Tenants still using an on-premises CFT Client store files on the customer server, so the cloud 30-day policy does not apply; retention is then customer-managed. ([Infor CFT presentation][cft-retention], [CloudSuite technical requirements][cloudsuite-req])

**Verified:** The M3 Data Import log table `EIMLOG` is one of the work tables deleted by `System logs. Delete` (CMS330) when the Import log option is selected. ([CMS330][cms330])

**Recommendation:** Do not auto-delete the uploaded file immediately after triggering the import. Keep it at least until the user has reviewed EVS110/MNS320/CRS420, then offer an explicit cleanup action. Do not infer import status from the file disappearing; that behavior is not documented. If the tenant relies on the 30-day cloud policy, document that files and a local audit copy may disappear independently; keep the app-side audit record longer if the customer needs it.

### 6.3 Security

**Verified controls:**

- ION API uses OAuth 2.0; backend services use the client-credentials grant and `.ionapi` credentials. ([Backend service app][backend-app])
- `M3BE-FileAdmin` controls upload/delete over `MvxFileTransfer`; `M3BE-FileViewer` controls view/download. ([BE files][be-files])
- SES005/SES400/SES405 can restrict which M3 API transactions the user may run. ([API Security][api-security])
- OAuth scopes, when enforced, are assigned to both the authorized app and the service account. ([OAuth scopes][scopes])

**Risks and required mitigations:**

- **Broad file permission:** `M3BE-FileAdmin` is root-wide. Use a dedicated service identity, not a consultant's personal M3 user. Restrict credential distribution and monitor use.
- **Wrong company/division:** pass `cono`/`divi` explicitly on `ImportFile`/`LstFiles` calls and validate them in the app before upload. The metadata shows these as optional context parameters defaulting to the user default. ([EVS100MI metadata][evs100mi-spec])
- **Path traversal / arbitrary path:** the file API accepts a relative path. The app must generate the path from a fixed `FileImport` prefix and a validated filename; never accept a raw user-supplied path.
- **Content risk:** the file API accepts `*/*`. Restrict to `.csv`/`.xlsx` generated by the app, reject macros and unexpected extensions, cap size, and validate the generated content before upload. EVS100 does not support scripts in XLSX. ([M3 Data Import][evs100])
- **Secret leakage:** never log the `Authorization` header, `.ionapi` contents, service-account keys, or raw tokens. Do not put credentials in the CSV/XLSX or in the audit record.
- **Audit:** enable ION API Gateway request/response logging only as required by tenant policy; it can capture business payloads. Prefer metadata-only app logging by default.

---

## 7. What this means for M3 Data Cleanser

### 7.1 Make EVS100 routing part of target metadata

The current build plan defines `M3_READY_<target>.csv` and says to strip `src_row`. That naming is **not EVS100-compatible**: EVS100 derives the API/transaction from the filename. ([Local plan][local-plan], [M3 Data Import][evs100])

Each curated target should carry, in Rust-owned target metadata:

```text
target name
import kind: MI | FNC
mi_program            e.g. MMS200MI
mi_transaction        e.g. AddItmBasic
fnc_program / pList / maintain_mode   when import kind = FNC
field_map             app column -> exact MI input field name
required fields
field lengths/types   validated against live MRS001/MRS002/MRS003 metadata
separator             comma or semicolon
filename_prefix
max_rows / max_bytes
idempotency notes
```

The four release-1 target areas do have MI programs in the M3 16.0 catalog: `MMS200MI`, `CRS610MI`, `CRS620MI`, and `PDS001MI`. The exact transaction for each load type must still be chosen and verified; do not infer it from the program name. ([MI catalog][evs100mi-catalog], [MRS001][mrs001])

The current sample header `ITNO,DESC,FACI,STAT` is user-facing, not an MI input header; for example, an item description field is not necessarily named `DESC` in the target transaction. ([Local sample][local-sample]) Mapping to exact MI field names is mandatory.

### 7.2 Generate EVS100-ready CSV, not generic CSV

For each target:

1. Map validated columns to exact MI input field names.
2. Emit only the fields the transaction accepts; include empty columns where required.
3. Format dates `yyyymmdd`, decimals with `.`, and no thousands separators.
4. Reject values containing the chosen separator until quoting behavior is verified.
5. Do not include `src_row` or other app-internal columns in the EVS100 file.
6. Name the file `<prefix>-<MIProgram>.<Transaction>.csv`, sanitized, ≤50 characters including extension. Use only alphanumeric/underscore characters in the free-name prefix; avoid extra hyphens or dots that could confuse the parser.
7. Keep the migration load order; one file per target.
8. Record the generated file hash and target/transaction in the migration audit.

Do not use multi-sheet XLSX as the release-1 default. Add it later only if a customer needs one workbook to sequence multiple targets.

### 7.3 Release-1 UX: upload and hand off

Recommended flow:

1. **Prepare load package** — validate and generate EVS100-ready CSV per target.
2. **Upload to M3** — explicit user action; show tenant, company/division, target, filename, size, and hash.
3. **Verify upload** — call `GET /files/FileImport`, match `FNAM`, display `lastModified`/`length`.
4. **Hand off** — show "Open EVS100 and run option 20 on this file" with the exact filename, or a deep link to EVS100 if the tenant supports it.
5. **Optional trigger** — only if the tenant feature flag is enabled and the user confirms; call `EVS100MI/ImportFile` and show the MI envelope result.
6. **Status guidance** — tell the user to check EVS110, MNS320, and CRS420. Do not show a green "imported" state from the MI response alone.
7. **Cleanup** — offer an explicit delete action after review; never silently delete the only evidence.

### 7.4 Do not use the browser-cookie prototype for this

The current `prototype_test_m3_connection` uses an embedded webview's M3 cookies and direct `/m3api-rest` calls. That is useful for a development spike, but it is not the supported CloudSuite production path and does not give the app a supported file-upload credential. Release 1 should use the ION API Authorized App / service account for both upload and `EVS100MI`. ([Local prototype][local-prototype], [ION integration][ion-integration])

### 7.5 Product decision wording

> For release 1, M3 Data Cleanser prepares EVS100-compatible CSV load files, uploads them to `MvxFileTransfer/FileImport` through the Infor M3 Business Engine Files API over ION API, verifies the upload, and guides the consultant to run EVS100 option 20. The app does not claim row-level import success. API-triggered EVS100 execution via `EVS100MI/ImportFile` is an optional, administrator-enabled follow-up after tenant verification; it is not part of the release-1 guarantee.

---

## 8. Unknowns and tenant verification

1. **EVS100MI availability and support:** confirm `EVS100MI/ImportFile` and `LstFiles` exist, are active, and are supported in the target M3 version. Check MRS001/MRS002 and ask Infor support whether `ImportFile` is a supported external contract.
2. **Async semantics:** confirm whether `ImportFile` returns after queue submission, what `bulkJobId` identifies, and whether any completion signal exists.
3. **Job identity:** confirm which M3 user the queued EVS101/EVS102 job runs as, and grant the target MI transactions to that user if it differs from the API caller.
5. **Status/log API:** determine whether EVS110/EIMLOG can be read through a supported API (for example a documented MI or an approved data service). Do not use broad `MDBREADMI`/`EXPORTMI` access just to poll logs.
6. **Result file:** confirm its folder, naming, and retention so the app can point users to it.
7. **File API limits:** measure maximum upload size, request timeout behavior, and whether the tenant uses buffered policies (10 MB cap).
8. **CSV parsing:** test quoted values, separator characters, UTF-8 BOM, line endings, empty trailing columns, and very long text fields.
9. **XLSX parsing:** test the control-sheet markers, multi-sheet sequencing, numeric/text formatting, and 30-character filename recommendation.
10. **Permissions:** verify `M3BE-FileAdmin`/`M3BE-FileViewer` enforcement on the API, SES005/SES400 behavior for `EVS100MI`, and company/division scoping.
11. **Audit identity:** decide whether the service account's M3 user is acceptable for EVS100/EVS110 audit, or whether a delegated/user-attributed flow is required.
12. **Retention:** confirm current cloud-storage retention (30 days per the 2024 Infor presentation) and the customer's on-prem CFT policy if applicable.
13. **Timezone:** `LMDT`/`LMTM` are M3 change date/time; confirm the tenant timezone before displaying them as upload time.
14. **Target mapping:** for each of MMS200/CRS610/CRS620/PDS001, confirm the exact MI transaction and its input fields/lengths for the intended load type.

---

## 9. Pilot checklist

1. Create a dedicated M3 integration user and an ION API Backend Service authorized app; download `.ionapi` and store it securely.
2. Grant `M3BE-FileAdmin` (upload/delete) to the integration user; test that a `M3BE-FileViewer`-only user is denied upload.
3. Configure SES005 or SES400/SES405 for only `EVS100MI` plus the target MI transactions actually used.
4. Verify `MvxFileTransfer/FileImport` exists and is empty or contains only expected files.
5. Upload a tiny valid CSV created by the app; confirm `201`, then `GET /files/FileImport` shows the file with expected size/time.
6. Open EVS100 and confirm the file is listed; run option 20 and observe EVS110/MNS320/CRS420.
7. Confirm the result file behavior for a file with deliberate row errors; record its path/naming.
8. If approved, call `EVS100MI/ImportFile` on a second test file; compare the MI envelope with the EVS100 manual result.
9. Re-test with a filename that already exists (`POST` should `409`; `PUT` should replace).
10. Test a file near 5 MB and 10 MB; record the actual ceiling and timeout.
11. Verify cleanup: `DELETE` removes the file, and the audit record still identifies what was uploaded.
12. Record all tenant-specific findings in the tenant profile before enabling the feature for users.

---

## Source key

All URLs accessed 2026-11-28.

| Source | Link |
|---|---|
| Infor Documentation, **M3 Data Import**, M3 BE 2026.08 / 16.x | <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/ujc1601954234987.html> |
| Infor Documentation, **Managing M3 BE files**, 16.x | <https://docs.infor.com/m3udi/16.x/en-us/m3coreuseradmin_smarthelp/m3cecoreag_cloud/xhs1515494945718.html> |
| Infor Developer Portal, **M3 Business Engine Files API** (root `MvxFileTransfer`; endpoint `file-management/v1`) | <https://developer.infor.com/foundation-rest-file-management-v1/m3-business-engine-files-api> |
| Infor Developer Portal, **Upload file (POST)** | <https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/upload-file> |
| Infor Developer Portal, **Upload file (PUT)** | <https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/upload-file-1> |
| Infor Developer Portal, **List files** | <https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/list-files> |
| Infor Developer Portal, **Delete file** | <https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/delete-file> |
| Infor Documentation, **API Security** (SES005, SES400, SES405) | <https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/ses005.html> |
| Infor Documentation, **Integration Solutions** (M3 APIs via REST/API Gateway/ION API, OAuth 2) | <https://docs.infor.com/m3cs/latest/en-us/m3cslib/solution_overview_m3cloudsuite/nfd1653031891654.html> |
| Infor Documentation, **Creating the ION API suite** (example `https://host/{tenant}/M3/m3api-rest/v2/execute/...`) | <https://docs.infor.com/m3cs/latest/en-us/m3cslib/industry_content_m3cloudsuite/vmw1731577228531.html> |
| Infor Documentation, **Creating a backend service authorized app** | <https://docs.infor.com/inforos/2026.10/en-us/useradminlib_cloud/apigatewayag_cloud/shq1761727161688.html> |
| Infor Documentation, **Configure OAuth 2.0 scopes** | <https://docs.infor.com/inforos/2026.09/en-us/useradminlib_cloud/apigatewayag_cloud/apv1777538461812.html> |
| Infor Documentation, **Infor API Gateway Administration Guide, Limitations** (payload/timeouts) | <https://docs.infor.com/inforos/2025.x/en-us/useradminlib_cloud/apigatewayag_cloud/ionapi_2025.x_apigatewayag_cloud_en-us.pdf> |
| Infor Documentation, **Time-outs** | <https://docs.infor.com/inforos/latest/en-us/useradminlib_cloud/apigatewayag_cloud/suq1590091642342.html> |
| Infor Documentation, **M3 API Repository Functionalities** (MRS001/MRS002/MRS003 verification) | <https://docs.infor.com/m3core/2026.10/en-us/useradminlib_cloud/m3coretechug_cloud/qkj1507022707115.html> |
| Infor Documentation, **API metadata** (MRS001/MRS002/MRS003) | <https://docs.infor.com/m3udi/latest/en-us/m3beud/appfoundhs/xoq1599470000802.html> |
| Infor Documentation, **MSF - M3 Application Foundation - M3 BE Functions using Transaction Archiving** (EIMLOG/CMS330) | <https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/wgz1567534222007.html> |
| Infor presentation, **M3BE Administrative Tools and CFT Cloud Storage** (Håkan Lundh, Infor; 2024-01-26), slides 10, 11, 18 | <https://infoteam.no/wp-content/uploads/2024/01/M3-Foundation-Cloud-Storage-og-M3CE-Administration-Hakan-Lundh-1.pdf> |
| Infor Documentation, **Infor CloudSuite Technical Requirements** (CFT cloud storage vs CFT client) | <https://docs.infor.com/cloudsuite/latest/en-us/cstechreqs/fud1649758514320.html> |
| Public mirror of generated M3 16.0 MI metadata, **EVS100MI** (`ImportFile`, `LstFiles`, `FNAM`, `FIET`, `FLSI`) | <https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/EVS100MI.json> |
| Public mirror of generated M3 MI catalog, **EVS100MI** and release-1 MI programs | <https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/MI_CATALOG.md> |
| Third-party XtendM3 sample calling `EVS100MI` `ImportFile` with `FNAM` | <https://github.com/GEPROCOR/xtendm3-extensions/blob/master/src/test/groovy/EXT116MI_ImpFileInterf.groovy> |
| Repository, [`BUILD_PLAN.md`](../../../BUILD_PLAN.md) (planned export naming and target scope) | [Local file](../../../BUILD_PLAN.md) |
| Repository, [`samples/items.csv`](../../../samples/items.csv) (current sample headers) | [Local file](../../../samples/items.csv) |
| Repository, [`src-tauri/src/m3_prototype.rs`](../../../src-tauri/src/m3_prototype.rs) (browser-cookie connection spike) | [Local file](../../../src-tauri/src/m3_prototype.rs) |

### Source-quality notes

- The Infor Documentation and Developer Portal pages are vendor-owned primary sources.
- `EVS100MI` is not published in the public M3 Data Import page. The `EVS100MI.json` and `MI_CATALOG.md` links are a public mirror of generated API metadata. They are used only to establish transaction names, input/output fields, and the `FileImport` description; verify them in the target tenant before treating them as a contract.
- The XtendM3 sample is third-party code, used only as corroboration for the bare-filename `FNAM` usage.
- The 30-day/100-day retention figures come from an Infor-authored 2024 presentation, not the current M3 Data Import page. Treat them as a starting point for tenant verification, not a universal policy.

<!-- Reference link definitions for the inline citations above. -->

[evs100]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/ujc1601954234987.html
[be-files]: https://docs.infor.com/m3udi/16.x/en-us/m3coreuseradmin_smarthelp/m3cecoreag_cloud/xhs1515494945718.html
[file-api-root]: https://developer.infor.com/foundation-rest-file-management-v1/m3-business-engine-files-api
[file-api-upload]: https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/upload-file
[file-api-replace]: https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/upload-file-1
[file-api-list]: https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/list-files
[file-api-delete]: https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/delete-file
[api-security]: https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/ses005.html
[ion-integration]: https://docs.infor.com/m3cs/latest/en-us/m3cslib/solution_overview_m3cloudsuite/nfd1653031891654.html
[ion-url-example]: https://docs.infor.com/m3cs/latest/en-us/m3cslib/industry_content_m3cloudsuite/vmw1731577228531.html
[backend-app]: https://docs.infor.com/inforos/2026.10/en-us/useradminlib_cloud/apigatewayag_cloud/shq1761727161688.html
[scopes]: https://docs.infor.com/inforos/2026.09/en-us/useradminlib_cloud/apigatewayag_cloud/apv1777538461812.html
[gateway-limits]: https://docs.infor.com/inforos/2025.x/en-us/useradminlib_cloud/apigatewayag_cloud/ionapi_2025.x_apigatewayag_cloud_en-us.pdf
[gateway-timeouts]: https://docs.infor.com/inforos/latest/en-us/useradminlib_cloud/apigatewayag_cloud/suq1590091642342.html
[mrs001]: https://docs.infor.com/m3core/2026.10/en-us/useradminlib_cloud/m3coretechug_cloud/qkj1507022707115.html
[api-metadata]: https://docs.infor.com/m3udi/latest/en-us/m3beud/appfoundhs/xoq1599470000802.html
[cms330]: https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/wgz1567534222007.html
[cft-retention]: https://infoteam.no/wp-content/uploads/2024/01/M3-Foundation-Cloud-Storage-og-M3CE-Administration-Hakan-Lundh-1.pdf
[cloudsuite-req]: https://docs.infor.com/cloudsuite/latest/en-us/cstechreqs/fud1649758514320.html
[evs100mi-spec]: https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/EVS100MI.json
[evs100mi-catalog]: https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/MI_CATALOG.md
[evs100mi-sample]: https://github.com/GEPROCOR/xtendm3-extensions/blob/master/src/test/groovy/EXT116MI_ImpFileInterf.groovy
[local-plan]: ../../../BUILD_PLAN.md
[local-sample]: ../../../samples/items.csv
[local-prototype]: ../../../src-tauri/src/m3_prototype.rs
