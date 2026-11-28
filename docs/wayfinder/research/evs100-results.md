# EVS100 execution triggers and result-file reconciliation

**Date:** 2026-11-28<br>
**Ticket:** [#12](https://github.com/msbuk1/M3DataCleanser/issues/12)<br>
**Scope:** CloudSuite M3 release 1, ION API Authorized App, curated MMS200 / CRS610 / CRS620 / PDS001 targets.<br>
**Status:** research complete. The upload and manual EVS100 path are verified. Row-level result handling is evidenced by Infor documentation but its file contract (folder, name, format, encoding) is not publicly documented and was not captured in the configured tenant.

## Executive answer

**Verified:** EVS100 lists files in `MvxFileTransfer/FileImport`; option 20 submits the file to EVS101 for `.csv` or EVS102 for `.xlsx`, and the import programs run in the M3 job queue. An import can produce a job record (MNS320), an import-log record (EVS110), an optional application message type 012 (CRS420), and, on row-level API errors, an error/result artifact in the M3 file-transfer area. The result file contains failed rows **with the original input string**, excludes successful rows, and is intended to be executable again after correction. ([M3DI], [MNS320-status], [CRS420], [CMS330])

**Not documented:** the result file's folder, name pattern, file format, encoding, whether `EIMLOG.LRIEFL` is the result file or a separate error log, and how long the file is kept. Infor documents the *purpose* of the result file but not its *contract*. ([M3DI])

**Metadata-evidenced, not publicly documented:** `EVS100MI/ImportFile` exists in generated M3 16.0 API metadata and the configured tenant's API program catalog lists `EVS100MI`. It takes a bare `FNAM` and returns the standard MI envelope with empty `records` and a `bulkJobId`. It is not a documented public contract, and the response does not prove row-level success. ([EVS100MI], [XtendM3 sample], [tenant-cache])

**Recommendation:** keep manual EVS100 option 20 as the release-1 guaranteed path. Treat API-triggered import and automated reconciliation as administrator-enabled pilots until a controlled tenant run captures the exact result-file contract. The result file is sufficient to build a corrected retry *file*; it is not sufficient on its own for a governed retry *record* because it carries no app row ID, approval, or stable run identity. A new human approval is a product control, not an Infor feature. ([Issue #6])

---

## 1. How EVS100 execution works

### 1.1 Documented path

The source file must be placed on the M3 File Transfer Disk in the `FileImport` directory. `M3 Data Import. Open` (EVS100) lists all files in that directory. Select the file and choose related option 20 = `Import`. EVS101 handles CSV and EVS102 handles XLSX; both are assigned to the M3 job queue and run in the background. ([M3DI])

The execution path is therefore:

```text
app / user uploads EVS100-ready file
  -> MvxFileTransfer/FileImport/<name>
  -> EVS100 option 20
  -> EVS101 (CSV) or EVS102 (XLSX)
  -> M3 job queue
  -> target MI/function-program transactions
```

`EVS100` itself is a selector/trigger; it does not perform the row-by-row import. The importer also validates using the target API/function-program business logic. ([M3DI])

### 1.2 `EVS100MI/ImportFile`

Generated M3 16.0 metadata describes `EVS100MI` as "Manages the File importing" and lists:

| Transaction | Input | Output |
|---|---|---|
| `ImportFile` | `FNAM` required, "File name(60)" | empty `records`; standard MI envelope |
| `LstFiles` | optional `FNAM` filter | `FNAM`, `LMDT`, `LMTM`, `FIET`, `FLSI` |
| `GetImportTempl` | `IMPG`, `IMTR`, optional `FTMD`, `SEP1`, `XLSX`, `TX50` | `REPL` field list |

`ImportFile` has one required input, `FNAM`. It does not expose an import-status or row-result transaction. The generated response schema is the generic MI envelope, including `nrOfSuccessfullTransactions`, `nrOfFailedTransactions`, `wasTerminated`, `errorCode`, `errorMessage`, `errorType`, `errorField`, and `bulkJobId`. ([EVS100MI])

A third-party XtendM3 sample writes a CSV into `FileImport` and calls `EVS100MI` `ImportFile` with a bare filename:

```groovy
textFiles.open("FileImport")
logFileName = usid + bjno + "-" + minm + "." + trnm + ".csv"
...
miCaller.call("EVS100MI", "ImportFile", ["FNAM": FNAM], handler)
```

That corroborates the bare-filename `FNAM` usage but does not establish a supported contract. ([XtendM3 sample])

The likely ION API call is:

```http
GET https://{ionapi-host}/{tenant}/M3/m3api-rest/v2/execute/EVS100MI/ImportFile
    ?FNAM={filename}&cono={company}&divi={division}
Authorization: Bearer {token}
Accept: application/json
```

### 1.3 Execution semantics and response handling

**Verified from the M3 Data Import page:** importer programs run in the background. A successful trigger means the request was accepted; it does not mean the rows loaded. ([M3DI])

**Metadata-evidenced:** `ImportFile` uses the normal MI GET-with-side-effects pattern. Its response records array is empty; the caller must rely on the envelope and on external evidence. `bulkJobId` is present in the generic schema but its relationship to the MNS320 `BJNO`/CJBCTL job number is not documented. ([EVS100MI])

**Operational consequence:** do not automatically retry a timed-out `ImportFile` call. It may have submitted a job already. Check the file listing, MNS320 job history, and EVS110 before retrying. This is a design inference from the background execution model, not a documented retry rule. ([M3DI], [MNS320-status])

### 1.4 Permissions

| Capability | Requirement | Evidence |
|---|---|---|
| Upload, replace, delete files in `MvxFileTransfer` | `M3BE-FileAdmin` | [BE-files] |
| View/download files only | `M3BE-FileViewer` | [BE-files] |
| Call `EVS100MI` | M3 API authorization for the user/service account | [API-security] |
| Call target MI transactions from EVS101/102 | Same API authorization for the target MI programs/transactions | [API-security] |
| View EVS110 / MNS320 / CRS420 | M3 program access, job-history access, and message-receiver rights | [M3DI], [MNS320-status], [CRS420] |

`M3BE-FileAdmin` is root-wide over `MvxFileTransfer`, not scoped to `FileImport`; use a dedicated integration identity. ([BE-files])

When M3 API security is enabled, authorization can be by transaction (`SES005` when `MNS090` API security = 1) or by role (`SES400`/`SES405` when = 2). Grant only `EVS100MI` plus the target MI transactions actually used. ([API-security])

**Unverified:** which M3 user the queued EVS101/EVS102 job runs as when `ImportFile` is used, and whether that user has the target MI authorizations. The M3 Data Import page says the pulse message goes to "the user that initiated the import"; it does not define the batch identity. ([M3DI])

---

## 2. Result artifacts and where to find them

### 2.1 Artifact map

| Artifact | Created by | Where / how to read it | What it proves | Limits |
|---|---|---|---|---|
| Uploaded source file | App or user | `MvxFileTransfer/FileImport`; BE Files API list/download | What was submitted | No import status |
| Job record | EVS101/EVS102 via QBATCH | `CJBCTL`, shown in MNS320 | Job accepted/started/finished/aborted | Status 30 does not prove row success |
| Import log (`EIMLOG`) | EVS101/EVS102 | EVS110; no documented MI; configured tenant has no `EVS110MI` | File, program/transaction, start/end, lines processed/failed, error-log filename, job number | Not row detail; one log per transaction or worksheet |
| Result / error file | EVS101/EVS102 | Referenced by `EIMLOG.LRIEFL`; folder/name not documented | Failed rows plus input string; errors | Format, encoding, location, retention unverified |
| Application message 012 | EVS101/EVS102 | CRS420; `CRS420MI` can read messages if authorized | Read/processed/failed counts | Must be active in CRS424; weak run correlation |
| Job/concept log | EVS101/EVS102 | MNS320/job log; concept `mvx.import.debug` | Severe errors and debug detail | Not a stable API; must be enabled |

Sources: [M3DI], [MNS320-status], [CRS420], [CMS330], [Concept-log].

### 2.2 EVS110 / `EIMLOG`

The M3 Data Import page says a log is created for each data import transaction or per worksheet. It includes the API program and completed transaction, start and end date/time, processed lines (successful and failed), failed actual lines, and the error log file for failed imports. ([M3DI])

The configured tenant's cached table metadata gives the physical fields. This is app-generated tenant metadata, not an Infor publication; the cached metadata version was `16.0.0.20260923084334.10` when read on 2026-11-28.

| Field | Description |
|---|---|
| `LRFNAM` | File name (60) |
| `LRIEFL` | Error log file name (60) |
| `LRIMPG` | Program (20) |
| `LRIMTR` | Transaction (40) |
| `LRLNPR` | Lines processed (9) |
| `LRLNFL` | Lines failed (9) |
| `LRDTXD` / `LRDTXT` | Execution start date / time |
| `LRDTND` / `LRDTNT` | Execution end date / time |
| `LRBJNO` | Job number (18) |
| `LRIMNU` / `LRCSQN` | Import number / sequence number |
| `LRCONO` | Company |
| `LRLMDT` / `LRLMTS` | Change date / timestamp |

**Important:** the table has no field for a result-file name, app row ID, approval ID, or target workbook sheet. `LRIEFL` is the only file handle. Whether it points to the row-level result file or to a separate error log is **not documented**. ([M3DI], [tenant-cache])

There is no `EVS110MI` in the generated 16.0 MI catalog or in the configured tenant's cached API program catalog. Do not design around a supported EVS110 API without a fresh tenant check. ([EVS100MI], [tenant-cache])

### 2.3 MNS320 / `CJBCTL`

MNS320 shows the batch job history. `CJBCTL` statuses are:

| Status | Meaning |
|---|---|
| 00 | Waiting for execution |
| 10 | On hold |
| 15 | Start failed |
| 20 | Executing/active |
| 25 | Finished abnormally (dump log) |
| 26 | Terminated by subsystem shutdown |
| 30 | Finished normally |
| 90 | Canceled |

([MNS320-status])

Generated 16.0 metadata has `MNS320MI/Get` and `/Lst`, returning job header fields (`BJNO`, `STAT`, `JOBQ`, `JBPR`, `JNA`, `JNU`, `CONO`, `DIVI`, dates, and `CHID`). It has no row-count or result-file fields. ([MNS320MI])

The configured tenant's cached API program catalog does **not** contain `MNS320MI` (it does contain `EVS100MI` and `CRS420MI`). Do not assume `MNS320MI` is callable in the tenant. Even if it is, status 30 is job-level, not business-row success. ([M3DI], [MNS320MI], [tenant-cache])

`MNS310` has a "Save job history" setting; successful jobs may not be retained in history if it is off. Abnormal jobs are always written. Verify the tenant's setting before relying on MNS320 as the only completion record. ([MNS310])

### 2.4 CRS420 / application message 012

The M3 Data Import page says message type 012 shows information related to execution: the number of records read, processed, and failed. The message type must be active in `Settings – Application Messages` (CRS424), and the `ProcessPulseAlert` BOD must be active for the pulse/execution report. ([M3DI], [CRS424], [CRS420])

CRS420 stores application messages in `CMAILB`; messages are deleted after the configured number of days in the CRS420 settings (status < 80). This is a mailbox, not an audit archive. ([CRS420], [tenant-cache])

Generated 16.0 metadata has `CRS420MI` with `Get` and several list transactions (for example `LstByRegDate`, `LstByActDate`), returning message type, text, registration date/time, receiver, status, and transfer data `DT01`–`DT16`. It can retrieve message 012 if the caller is authorized and can identify the receiver/date, but there is no documented import-run key. ([CRS420MI])

**Correlation risk:** if the app triggers the import with a service account, message 012 may be addressed to that account, not the human consultant. Whether `CRS420MI` can read another user's messages, or whether the message text contains a stable file/run identifier, is unverified. ([M3DI], [CRS420MI])

### 2.5 Result file in `MvxFileTransfer`

**Documented behaviour:** API errors are recorded in a result file together with the input data string. Successful transactions are not included. The result file is immediately executable after correcting the failing data. ([M3DI])

**Not documented:** where the result file is written, what it is named, whether it is CSV/XLSX/text, its encoding, whether it has an error column, whether it preserves input order, and how long it is retained. The only documented folder is `FileImport` for source files. Because EVS100 only lists `FileImport`, a result file that is "immediately executable" must either be written there or be copied there; this is an inference, not a documented guarantee. ([M3DI])

**Result-file retrieval:** the M3 Business Engine Files API uses `MvxFileTransfer` as its root. It supports list, download, upload, replace, and delete. Once the folder and filename are known:

```http
GET https://{ionapi-host}/{tenant}/M3/foundation-rest/file-management/v1/files/FileImport
GET https://{ionapi-host}/{tenant}/M3/foundation-rest/file-management/v1/file/FileImport/{filename}
```

Use `GET /files/{relative-folder}` and `GET /file/{relative-path}` if the artifact is outside `FileImport`. Upload uses `POST` (201, 409 if the name exists); replace uses `PUT` (201); delete uses `DELETE` (204). The API returns bytes, not import status. ([BE-files-api], [File-list], [File-upload], [File-replace], [File-delete])

There is no server-side hash field. Compute a local SHA-256 of the downloaded result file and keep it with the run evidence.

### 2.6 Retention

| Artifact | Retention / cleanup | Evidence |
|---|---|---|
| `MvxFileTransfer` files under cloud CFT storage | 30 days for files; 100 days for log files (2024 Infor presentation) | [CFT-retention] |
| `EIMLOG` | Deleted by `System logs. Delete` (CMS330) when "Import log" is selected | [CMS330] |
| CRS420 messages | Deleted after the configured number of days in CRS420 settings | [CRS420] |
| `CJBCTL` job history | Depends on MNS310 "Save job history"; cleanup is manual/recommended weekly | [MNS310], [MNS320-status] |

**Consequence:** download and store the result file and EIMLOG/CRS420 snapshots immediately after each run. Do not treat M3 as a long-term reconciliation archive.

---

## 3. What distinguishes accepted, rejected, validation, and failure

| Outcome | Evidence | Confidence |
|---|---|---|
| Accepted row | Absent from the result file; counted in EIMLOG/CRS420 aggregates | Documented intent; exact count semantics need a controlled run |
| Rejected by target API business logic | Present in result file with input string and error text | Documented |
| Validation/format error before or during API call | May be a severe error (job canceled) or an API error (result file); not clearly separated in the public page | **Unverified** |
| Job-level import failure | CJBCTL status 15/25/26; pulse message/job log; result file may not exist | Documented |
| Import completed with some row failures | CJBCTL is expected to end at status 30 while EIMLOG still exposes failed lines | Expected; verify with a controlled run |

The M3 Data Import page explicitly separates "severe errors that canceled the execution" from "errors returned from the API business logic". Only the latter are clearly documented as result-file content. ([M3DI])

**Count semantics:** `EIMLOG.LRLNPR` ("Lines processed") and `LRLNFL` ("Lines failed") are the available counts. The page describes processed lines as "(successful and failed)", which suggests `LRLNPR` may be the total attempted and `LRLNFL` the failed subset. Do not compute "accepted = processed - failed" in production until a controlled run confirms whether processed includes failed. ([M3DI], [tenant-cache])

CRS420 message 012 gives read/processed/failed counts, but it is a secondary signal and may be inactive or addressed to another user. ([M3DI])

---

## 4. Can the failed-row output support a corrected retry workbook?

### 4.1 What Infor guarantees

Infor's intended workflow is explicit: the result file contains the failed rows plus the input data, excludes successful rows, and is immediately executable after correction. That is exactly the shape of a retry file. ([M3DI])

So, for the narrow operation of correcting failed rows and re-importing them, **yes**: use the result file as the base, correct the failed values, keep the target/transaction routing valid, and re-import. Do not re-import the successful rows.

### 4.2 What it does not provide

The result file alone is **not** a governed retry record:

- It has no documented schema, header, error-column layout, encoding, or line order. ([M3DI])
- It cannot contain the app's `src_row` or other internal columns: EVS100 only accepts target MI input fields, so the app must strip internal columns from load files. ([M3DI], prior [EVS100-upload] note)
- It does not identify which approval, migration set, target, or run produced it.
- If the input contains duplicate or near-duplicate rows, the failed rows may not be uniquely traceable back to source rows without a natural key and occurrence index.
- If the failure is job-level/severe, there may be no result file at all.
- For XLSX, a log is created per worksheet; multiple result artifacts or a workbook-level result may exist. The granularity is not documented. ([M3DI])

### 4.3 Practical retry design

The app should build a **retry manifest** at load-file generation time, not after the fact:

```text
run_id
approval_id
target / MI program / transaction
generated filename + SHA-256
row ordinal in generated file
src_row
natural key (if the target has one)
canonical row signature (all emitted field values)
```

Then, after EVS100:

1. Download the result file and hash it.
2. Parse its header and rows; record its exact format/encoding.
3. Match each failed row to the manifest by natural key first, then by exact canonical row signature plus occurrence index.
4. If a failed row cannot be matched uniquely, stop and require human review; do not guess.
5. Build the retry file from the result file, not from the original source, so the Infor-generated error rows and input strings are preserved.
6. Rename the retry file to a valid EVS100 name if the generated result name is not accepted. The filename still must match `<FreeName>-<MIProgram>.<Transaction>.csv` (or the XLSX equivalent); extra hyphens or suffixes may break routing. Verify with the tenant.
7. Upload with `POST` to a new name; do not overwrite the original evidence with `PUT`.
8. Require a new human approval tied to the retry file hash and run ID, then re-import.

### 4.4 Does retry need a new approval?

**Product answer: yes.** Issue #6 locks "human approval before every import and before re-import of corrected rows." ([Issue #6])

**Infor answer: no such concept exists.** The result file and `EVS100MI` have no approval field or approval gate. Approval is entirely an app-side control. Do not claim M3 enforces it.

---

## 5. What remains tenant/version-dependent

1. **`EVS100MI/ImportFile` support and activation.** It is in generated 16.0 metadata and the configured tenant exposes `EVS100MI`, but it is not publicly documented as a supported external contract. Confirm `ImportFile` and `LstFiles` in MRS001/MRS002, including input length, mandatory rules, and whether the transaction is active. ([EVS100MI], [MRS001])
2. **Asynchronous semantics and correlation.** Confirm whether `ImportFile` always submits a job, what `bulkJobId` contains, whether it equals the MNS320 `BJNO`, and whether any completion signal exists. ([EVS100MI], [M3DI])
3. **Batch identity and permissions.** Confirm which M3 user the queued EVS101/EVS102 job runs as, and whether that user has the target MI transaction rights. ([M3DI], [API-security])
4. **Result-file contract.** Capture the folder, filename pattern, extension, encoding, delimiter, header/error columns, row order, duplicate handling, and whether `LRIEFL` is the result file or a separate error log. ([M3DI])
5. **Result-file visibility.** Confirm whether result files appear in `FileImport` and in `EVS100MI/LstFiles`, or in another `MvxFileTransfer` subfolder. ([M3DI], [EVS100MI])
6. **Result-file retention.** Confirm the tenant's cloud/CFT storage policy; the 30-day/100-day figures are from a 2024 Infor presentation, not the current M3 Data Import page. ([CFT-retention])
7. **EIMLOG access and semantics.** There is no `EVS110MI` in the generated catalog or tenant catalog. If the tenant exposes another API, confirm it; otherwise reconciliation is UI/manual or requires an approved data-access path. Confirm whether `LRLNPR` includes failed rows. ([EVS100MI], [M3DI], [tenant-cache])
8. **CRS420 availability and correlation.** Confirm message type 012 is active in CRS424, who receives it when the app triggers the import, how long it is retained, and whether `CRS420MI` can read it for the integration user. ([M3DI], [CRS424], [CRS420MI])
9. **MNS320MI availability.** Generated metadata has `MNS320MI`, but the configured tenant's cached program catalog does not. Confirm in the tenant before designing a job-status poll. ([MNS320MI], [tenant-cache])
10. **XLSX per-worksheet behaviour.** Confirm whether EVS102 produces one result file per worksheet, one workbook, or a mix; and how the control sheet is represented in a retry workbook. ([M3DI])
11. **Version drift.** The documentation used here is M3 2026.08 / 16.x; the configured tenant cached metadata version is `16.0.0.20260923084334.10`. Re-verify after fixpacks or M3 upgrades. ([M3DI], [tenant-cache])
12. **Cloud vs on-premises storage.** The retention and file-store behaviour differ if the tenant uses a CFT Client rather than cloud storage. ([CFT-retention])

### Current-tenant metadata note

The configured development tenant's local M3 metadata cache (read 2026-11-28, metadata version `16.0.0.20260923084334.10`) contains `EVS100MI` ("Import File") and `CRS420MI` ("Application Messages"), and the physical tables `EIMLOG`, `CJBCTL`, and `CMAILB`. It does **not** contain `EVS110MI`, `MNS320MI`, or `MNS310MI` in the API program catalog. This cache is app-generated evidence, not an Infor publication, and the absence of a program from the catalog is not absolute proof that no API exists in every context. No live tenant API call was made for this note because the available configured credential is an interactive authorization-code app, not a backend service credential.

---

## 6. Tenant verification checklist

Run this against a non-production company/division with uniquely named test keys:

1. Upload a CSV with three rows: one valid, two deliberately invalid for the target API. Record every file in `FileImport` before and after.
2. Run EVS100 option 20. Record the CJBCTL/MNS320 job number/status and the EVS110 `EIMLOG` row.
3. Capture `LRIEFL`; list `FileImport` and the `MvxFileTransfer` root; download every new file. Record its name, extension, size, encoding, delimiter, header, and row content.
4. Compare the result file rows with the input and with `LRLNPR`/`LRLNFL`. Determine whether processed includes failed, whether successful rows are excluded, and whether order/duplicates are preserved.
5. Correct the result file and re-import it under a new valid EVS100 filename. Confirm only the failed rows load and the previously successful rows are not duplicated.
6. Repeat with a multi-sheet XLSX containing one valid and one invalid worksheet. Record the number of EIMLOG rows and result artifacts, and whether the control sheet survives.
7. Force a severe/format failure (wrong header, wrong filename, missing file) and record the job status, pulse/job log, and whether any result file exists.
8. Test `EVS100MI/ImportFile` on a second file. Compare its envelope and `bulkJobId` with the MNS320 job, and confirm whether a duplicate call creates a second job.
9. Test permissions: a user with only `M3BE-FileViewer` should be denied upload/delete; a user without `EVS100MI` or target MI authorization should be denied.
10. Record retention by checking the same artifacts after the tenant's documented retention period, and record which M3 user receives message 012.
11. Record all findings in the tenant profile before enabling API-triggered import or automated reconciliation.

---

## 7. Recommendation for release 1

**Guaranteed path:** prepare EVS100-ready files, upload to `MvxFileTransfer/FileImport`, verify with `GET /files/FileImport`, and guide the consultant to run EVS100 option 20. This is supported by public documentation and the BE Files API. ([M3DI], [BE-files-api])

**Pilot-only path:** `EVS100MI/ImportFile` after tenant verification, behind an administrator flag and an explicit user confirmation. Show the MI envelope and submit it as "request accepted", never as "rows imported". ([EVS100MI], [Issue #6])

**Reconciliation:** capture EIMLOG/CRS420 snapshots and download the result file immediately. Build a retry manifest that links failed rows to `src_row` and the original approval. Use the result file as the retry base when it is available; otherwise fall back to human review. Do not promise automated row-level reconciliation until the tenant pilot confirms the result-file contract. ([M3DI], [Issue #6])

**Do not:** treat CJBCTL status 30 as business success, treat `ImportFile` HTTP 200 as row success, auto-retry a timed-out trigger, or re-import successful rows with Add transactions. ([M3DI], [MNS320-status], [EVS100MI])

---

## Source key

All URLs accessed 2026-11-28. The M3 Data Import page was checked in both the 2026.08 and 16.x libraries; the 2026.08 text is used unless noted.

| Ref | Source |
|---|---|
| [M3DI] | Infor Documentation, **M3 Data Import**, M3 BE 2026.08: <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/ujc1601954234987.html>; 16.x: <https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/ujc1601954234987.html> |
| [MNS320-status] | Infor Documentation, **Finding interrupted batch jobs** (CJBCTL statuses, MNS320): <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/hdu1567532616374.html> |
| [MNS310] | Infor Documentation, **Start and execute batch job** (MNS310, "Save job history"): <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/xqr1567532583748.html> |
| [CRS420] | Infor Documentation, **Application Messages and Detailed Messages** (CRS420): <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/cms421.html> |
| [CRS424] | Infor Documentation, **Set Up the M3 Application Message System** (CRS424): <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/crs424.html> |
| [CMS330] | Infor Documentation, **MSF - M3 Application Foundation** (EIMLOG deletion via CMS330): <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/wgz1567534222007.html> |
| [Concept-log] | Infor Documentation, **Using Concept Logging** (`mvx.import.debug`): <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/bot1614956690620.html> |
| [BE-files] | Infor Documentation, **Managing M3 BE files** (`MvxFileTransfer`, `M3BE-FileAdmin` / `M3BE-FileViewer`): <https://docs.infor.com/m3core/2026.11/en-us/useradminlib_cloud/m3cecoreag_cloud/xhs1515494945718.html> |
| [BE-files-api] | Infor Developer Portal, **M3 Business Engine Files API** (root `MvxFileTransfer`, `file-management/v1`): <https://developer.infor.com/foundation-rest-file-management-v1/m3-business-engine-files-api> |
| [File-list] | Infor Developer Portal, **List files**: <https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/list-files> |
| [File-upload] | Infor Developer Portal, **Upload file (POST)**: <https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/upload-file> |
| [File-replace] | Infor Developer Portal, **Upload file (PUT)**: <https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/upload-file-1> |
| [File-delete] | Infor Developer Portal, **Delete file**: <https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/delete-file> |
| [API-security] | Infor Documentation, **API Security** (SES005, SES400, SES405): <https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/ses005.html> |
| [MRS001] | Infor Documentation, **API metadata** (MRS001/MRS002/MRS003): <https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/xoq1599470000802.html> |
| [EVS100MI] | Public mirror of generated M3 16.0 MI metadata, **EVS100MI** (`ImportFile`, `LstFiles`, `FNAM`, `FIET`, `FLSI`): <https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/EVS100MI.json> |
| [MNS320MI] | Public mirror of generated M3 16.0 MI metadata, **MNS320MI** (`Get`, `Lst`, job header fields): <https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/MNS320MI.json> |
| [CRS420MI] | Public mirror of generated M3 16.0 MI metadata, **CRS420MI** (`Get`, `LstByRegDate`, message fields): <https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/CRS420MI.json> |
| [XtendM3 sample] | Third-party XtendM3 sample calling `EVS100MI` `ImportFile` with `FNAM`: <https://github.com/GEPROCOR/xtendm3-extensions/blob/master/src/test/groovy/EXT116MI_ImpFileInterf.groovy> |
| [CFT-retention] | Infor presentation, **M3BE Administrative Tools and CFT Cloud Storage** (2024), slides on ION API file access and 30-day/100-day retention: <https://infoteam.no/wp-content/uploads/2024/01/M3-Foundation-Cloud-Storage-og-M3CE-Administration-Hakan-Lundh-1.pdf> |
| [EVS100-upload] | Prior Wayfinder research note for ticket #2, **EVS100 load-file handoff through ION API**: <https://github.com/msbuk1/M3DataCleanser/blob/research/evs100-upload/docs/wayfinder/research/evs100-upload.md> |
| [Issue #6] | Wayfinder decision, **Set the release-1 product boundary and EVS100 handoff** (approval before every import/re-import): <https://github.com/msbuk1/M3DataCleanser/issues/6> |
| [tenant-cache] | Local app-generated M3 metadata cache for the configured development tenant, metadata version `16.0.0.20260923084334.10`, read 2026-11-28. Files: `api-programs-v1.json`, `table-columns.json`. Not an Infor publication. |

### Source-quality notes

- Infor Documentation and the Infor Developer Portal are vendor-owned primary sources.
- `EVS100MI.json`, `MNS320MI.json`, and `CRS420MI.json` are public mirrors of generated M3 16.0 API metadata. They establish names, fields, and response schemas, but they are not a published product contract. Verify in the target tenant's MRS001/MRS002.
- The XtendM3 sample is third-party code, used only as corroboration of the bare-filename `FNAM` call.
- The 30-day/100-day retention figures are from an Infor-authored 2024 presentation, not the current M3 Data Import page.
- The local tenant cache is generated by the app's own metadata calls. It is evidence of the configured tenant's metadata at the read time, not a reproducible public source.

<!-- Reference definitions so the inline citation labels are clickable. -->

[M3DI]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/ujc1601954234987.html
[MNS320-status]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/hdu1567532616374.html
[MNS310]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/xqr1567532583748.html
[CRS420]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/cms421.html
[CRS424]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/crs424.html
[CMS330]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/wgz1567534222007.html
[Concept-log]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/bot1614956690620.html
[BE-files]: https://docs.infor.com/m3core/2026.11/en-us/useradminlib_cloud/m3cecoreag_cloud/xhs1515494945718.html
[BE-files-api]: https://developer.infor.com/foundation-rest-file-management-v1/m3-business-engine-files-api
[File-list]: https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/list-files
[File-upload]: https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/upload-file
[File-replace]: https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/upload-file-1
[File-delete]: https://developer.infor.com/foundation-rest-file-management-v1/file-management-v1/delete-file
[API-security]: https://docs.infor.com/m3udi/16.x/en-us/m3beud/appfoundhs/ses005.html
[MRS001]: https://docs.infor.com/m3udi/2026.08/en-us/m3beud/appfoundhs/xoq1599470000802.html
[EVS100MI]: https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/EVS100MI.json
[MNS320MI]: https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/MNS320MI.json
[CRS420MI]: https://github.com/chirathrc/KB_Infor_Technical/blob/master/m3-api/mi-swagger/CRS420MI.json
[XtendM3 sample]: https://github.com/GEPROCOR/xtendm3-extensions/blob/master/src/test/groovy/EXT116MI_ImpFileInterf.groovy
[CFT-retention]: https://infoteam.no/wp-content/uploads/2024/01/M3-Foundation-Cloud-Storage-og-M3CE-Administration-Hakan-Lundh-1.pdf
[EVS100-upload]: https://github.com/msbuk1/M3DataCleanser/blob/research/evs100-upload/docs/wayfinder/research/evs100-upload.md
[Issue #6]: https://github.com/msbuk1/M3DataCleanser/issues/6
[tenant-cache]: #current-tenant-metadata-note
