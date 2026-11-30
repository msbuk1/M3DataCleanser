# Slice 9 — Upload, EVS100 handoff, and cleanup

**Date:** 2026-11-30
**Branch:** `prototype/cleansing-plan`
**Status:** locally implemented and covered by mock tests. The live file-list check returned HTTP 403 for the signed-in user; upload and cleanup remain live-pending until `M3BE-FileAdmin` or the file-API entitlement is granted.

## Delivered

### M3 BE Files API client

- `connection.rs` now has a generic ION API request path that keeps the HTTP
  status and raw body:

  ```text
  <host>/<tenant>/M3/foundation-rest/file-management/v1/file/FileImport/<name>
  <host>/<tenant>/M3/foundation-rest/file-management/v1/files/FileImport
  ```

- `POST` creates a file. `409` is surfaced as a conflict; nothing is
  overwritten. `PUT` is available only through an explicit replace command.
  `DELETE` is available only through an explicit cleanup command.
- The upload body is binary with `Content-Type: text/csv`. `Content-Length` is
  left to the HTTP client, because manually setting it truncated files on some
  M3 BE versions.
- Path segments are validated and encoded; `..`, separators, and empty segments
  are rejected.
- Interactive sessions that expire return a clear sign-in message; a backend
  service token is refreshed once on `401`.

### Upload gate and file checks

- Upload requires the current approval: live MI snapshot, current source,
  plan/mapping/contract/validation hashes, and the exact generated file.
- The generated file hash and size are checked again immediately before upload.
- The CSV is validated before sending: UTF-8 without a BOM, no NUL, no
  `src_row`, header equal to the approved columns, and the approved record
  count. The parser handles quoted fields with embedded newlines.
- The release limits remain 10,000 rows and 10 MiB.
- The remote name adds a six-character run token to the generated name, keeping
  the `-<MIProgram>.<Transaction>.csv` suffix and a 50-character maximum. For
  the pilot run:

  ```text
  M3MW-MMS200-Basic-984434-MMS200MI.AddItmBasic.csv
  ```

### Receipts

`evidence/<run_id>/upload.json` records:

- tenant, company, division, target;
- local file name, remote file name, SHA-256, size, rows;
- HTTP status and the matching FileImport list entry (`filename`,
  `lastModified`, `length`);
- approver, approval timestamp, operator, `authenticated_as`,
  `execution_identity`, `trigger_mode`, request/completion timestamps;
- outcome: `verified`, `conflict`, `uploaded-unverified`, or `failed`.

A network timeout or a `5xx`/`408` is recorded as `uploaded-unverified`, not as
a false success. A `403`, `429`, or other `4xx` is recorded as `failed` and can
be retried after the cause is fixed.

`evidence/<run_id>/cleanup.json` records:

- the exact remote file name, recorded hash/size/rows;
- list metadata before the delete, HTTP status, whether the file was still
  listed, and outcome (`deleted`, `already-absent`, `unverified`, `failed`);
- approver (when an approval record still exists), operator,
  `authenticated_as`, `execution_identity`, `trigger_mode`, and timestamps.

A failed delete leaves the file in place and is recorded. An unverified delete
may have succeeded; the receipt says so and the list must be checked. Cleanup
does not depend on a current approval, so a stale approval cannot strand the
remote file.

### UI

`ApprovalPanel.svelte` now contains an **Upload & handoff** section:

- exact remote and local names, rows, size, hash, approver, tenant, company,
  division, and the identity M3 will record;
- **Upload to FileImport** and **Check remote file**;
- the last upload receipt and its list metadata;
- an explicit **Replace remote file** confirmation after `409` or an existing
  remote file;
- EVS100 option 20 instructions, the exact file name, EVS110/MNS320/CRS420
  review, and a statement that the app does not claim row-level success;
- an **Explicit cleanup** action that requires the exact file name and a
  confirmation, plus the cleanup receipt.

The target card action is now **Approve & upload**. The run status becomes
`uploaded` after a verified upload and returns to `approved` after a verified
cleanup.

Approval evidence export also copies `upload.json` and `cleanup.json` when they
exist and includes them in `evidence.json`.

### Credential-load diagnostics

- A rejected `.ionapi` now shows its reason at the **top of Settings**, not at
  the bottom of the page.
- Failed loads are appended to `connection-diagnostics.log` in the app-local
  data directory with only the path, timestamp, and error. Secrets, tokens, and
  file contents are not logged.
- Interactive SSO files must use a loopback redirect (`http://localhost:8080` or
  `127.0.0.1`). Files with a remote redirect or custom scheme are rejected by
  design; the Settings hint says so.

### Identity

The receipt records the actual ION API identity that performs the upload:

- interactive SSO: the signed-in consultant;
- backend-service credential: its dedicated integration user.

The human operator is recorded separately. The UI shows **M3 will record this
as …** before upload. This replaces the earlier assumption that every upload
would use a dedicated integration user.

## Automated verification

- `cargo test --manifest-path src-tauri/Cargo.toml`: **114 passed**.
- New tests cover remote-name uniqueness and length, path rejection, CSV
  validation (header, rows, BOM, `src_row`, invalid UTF-8, quoted newlines),
  list parsing, remote-state classification, receipt fields, and upload/cleanup
  evidence export.
- `npm run check`: 0 errors, 0 warnings.
- `npm run build`: passes.
- `python -m pytest`: unchanged legacy suite.
- Installer rebuilt and smoke-tested:
  - Artifact: `src-tauri/target/release/bundle/nsis/M3 Migration Workbench_0.1.0_x64-setup.exe`
  - Size: 69,884,333 bytes (66.65 MiB)
  - SHA-256: `ABC9063B9F2A4E0E5EC6058337149ED65A81DD576B6AFDD733025566E170ECC0`
  - Bundled sidecar unchanged at 63,584,996 bytes (60.64 MiB).
  - `scripts/smoke-installed.ps1` passed: silent install, installed sidecar
    ping/read/apply/export, installed app window ready, silent uninstall.

## Live verification

### 2026-11-30 15:13 UTC — FileImport list blocked

- Signed in interactively as `MATBRO25` (the same account used for the Slice 6/8
  checks).
- Requested `GET /ICSGDENA002_DEV/M3/foundation-rest/file-management/v1/files/FileImport`.
- The response was **HTTP 403**. The recorded error is:

  ```text
  ION API denied access to M3 BE file transfer. The account needs M3BE-FileAdmin
  on MvxFileTransfer; M3BE-FileViewer is read-only.
  ```

- No remote file was created or deleted.
- The check is recorded at
  `evidence/9844345d-d171-4a73-8688-f47bec5f1308/remote-check.json`. The next
  check also records any gateway detail appended to the 403 message.

This blocks the live upload/verify/cleanup milestones. The implementation still
passes the mock and contract tests; the pending tenant action is to grant
`M3BE-FileAdmin` to the upload identity (or confirm that the ION API Authorized
App is entitled to the M3 BE Files API) and then repeat the check.

### Next live check

1. Open the pilot project and the MMS200 target.
2. Open **Approve & upload** and click **Check remote file**.
3. If the list is readable, upload the approved CSV and confirm the receipt and
   FileImport listing.
4. Run EVS100 option 20 manually and review EVS110/MNS320/CRS420.
5. Use **Explicit cleanup** only after review and confirm the cleanup receipt.

A `403` means the signed-in user needs `M3BE-FileAdmin` on `MvxFileTransfer`
(`M3BE-FileViewer` is read-only). The tenant still needs to confirm CFT
retention, `409`/filename behavior, and the execution identity recorded for
interactive-SSO uploads.

## Limits and follow-ups

- The live file-API check is the remaining Slice 9 gate.
- The AgriTST tenant needs a new backend-service or loopback Authorized App;
  the supplied `AgriTST.ionapi` is a Teams app with a remote callback. See
  `docs/tenant-agritst-request.md`.
- The upload uses `text/csv`; confirm the tenant accepts it. If not, switch to
  `application/octet-stream` without changing the body or receipts.
- The list call verifies name and size; M3 does not return a content hash.
  The local approval hash remains the content authority.
- Failed or unverified transfers must be checked against the FileImport list
  before retrying; there is no automatic retry.
- No remote file is deleted by `Forget`, project close, project archive, or
  project removal.
