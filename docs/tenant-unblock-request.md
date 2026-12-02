# Tenant access request — interactive SSO and read authorization

**Date:** 2026-11-30
**Environment:** `ICSGDENA002_DEV`
**ION API host:** `https://mingle-ionapi.inforcloudsuite.com`
**Purpose:** unblock live verification of Slice 6 (tenant connection + MI metadata)
and Slice 7 (read-only M3 record lookup).

For the alternate **AgriTST** tenant (`HMWFYQCQWGXQLWNY_TST`), see
`docs/tenant-agritst-request.md`. The supplied `AgriTST.ionapi` is a
`Coleman DA Microsoft Teams` app with a remote callback, so the desktop
loopback SSO flow cannot use it; a new backend-service or loopback registration
is required.

## Current status

The two development `.ionapi` files available on this machine
(`Odin_SDK_DEV.ionapi`, `H5SDK_DEV.ionapi`) are **Authorization Code** apps. A
client-credentials token request returns:

```text
unsupported_grant_type: Unsupported grant type client_credentials.
Expected one of authorization_code
```

The workbench now supports **interactive SSO** as a release option, so those
authorization-code registrations can be used directly: choose the `.ionapi`,
click **Sign in and test**, and complete the M3 sign-in. The token stays in
memory and the ephemeral WebView2 profile is removed when the window closes.

Live verification succeeded on 2026-11-30 as `MATBRO25`, company `750`,
division `AAA`, language `GB`. CRS610 and MMS200 returned live MI snapshots.
`CRS610MI/LstByNumber` returned 50 customer rows for `CUNO=1`, and paging to
page 2 works; the MMS200 Basic, Facility, and Warehouse Get reads returned the
selected item records, and `MMS200MI/LstItmByItm` listed items and paged through
Reference → M3 records. `PDS001MI/List` returned product structures, and
`PDS001MI/Get` returned the singular structure once `STRT` was supplied with
`FACI` and `PRNO`. MMS200 initially returned a 403 for run division `001`; use a
division the signed-in user can access.

A **backend-service** Authorized App is still useful for a dedicated integration
identity and future unattended work. The app supports both backend-service grant
styles:

- `client_credentials` when the `.ionapi` has `ci`/`cs`;
- `password` with a service account when the `.ionapi` also has `saak`/`sask`.

The declared read transactions have now been exercised live. The remaining
tenant items are the exact transaction/key documentation, the permission-denial
case, and the separate file-API access for Slice 9. The backend-service app is
optional.

Slice 7 is locally implemented: the target catalogue declares the reads listed
below, the Reference surface runs only declared `Get`/`Lst` transactions, and
results are paged and session-only. `CRS610MI/LstByNumber` is live-verified; the
other reads still need the tenant authorization described here.

---

## Optional request for a backend-service credential

> Please create a **new** Authorized App in ION API for the M3 Migration
> Workbench. Please do not reuse an existing Web, Mobile, or desktop app; those
> only support interactive authorization-code login.
>
> - **Type:** Backend Service
> - **Name:** `M3MIGRATION_WORKBENCH_DEV`
> - **Grant Type:** Client Credentials if the tenant supports it; otherwise
>   Password Credentials with a dedicated service account.
> - **API access:** the tenant's M3 API (`.../M3/m3api-rest/v2/execute/...`).
> - **Download:** the `.ionapi` credential. If using Password Credentials, use
>   **Download Credentials → Create Service Account** so the file contains
>   `saak` and `sask`.
> - **M3 read access:** the service account needs `MNS150MI/GetUserData` and
>   `MRS001MI/LstAdtFieldInf`, for company `750` and division `AAA` (confirm if
>   different). No Add/Change access is needed.
> - **Delivery:** place the file on the workstation or an approved secure share
>   and send only the path. Do not email or chat the file contents.

## Optional copy-paste request for a backend-service credential

> Hello,
>
> Interactive SSO is now verified for the **M3 Migration Workbench** in the
> `ICSGDENA002_DEV` environment, so this request is optional. We would still like
> a dedicated backend-service identity for future unattended work and a clean
> separation from the consultant's M3 account.
>
> Please create a **Backend Service** Authorized App for this integration and
> provide its `.ionapi` file. The app should use the **Client Credentials** grant
> if the tenant's ION API version supports it; otherwise use **Password
> Credentials** with a dedicated service account (the `.ionapi` will then include
> `saak`/`sask`). It must not be an Authorization Code or Web app.
>
> Please also confirm:
>
> 1. The app is entitled to the **M3 API** used by this tenant
>    (`.../M3/m3api-rest/v2/execute/...`).
> 2. The dedicated M3 integration user, and that it has read-only API access to
>    the transactions listed below. No Add/Change MI access is needed.
> 3. The non-production company, division, and language to use. The existing
>    development context is company `750`, division `AAA`; tell us if that is
>    still correct for this work.
> 4. The exact read transaction names exposed by MRS001 for CRS610MI, CRS620MI,
>    MMS200MI, and PDS001MI, so we configure only tenant-approved reads.
> 5. Pagination limits (`maxrecs` cap), rate limits, and the M3 audit identity
>    recorded for those reads.
>
> Please do not send the `.ionapi` secret by email or chat. Place the file in the
> agreed local or secure-share location and tell us the path; the app reads it
> locally and remembers only the path.
>
> Thank you.

---

## File API request for Slice 9 (upload, handoff, cleanup)

Slice 9 uses the M3 BE Files API:

```text
https://mingle-ionapi.inforcloudsuite.com/ICSGDENA002_DEV/M3/foundation-rest/file-management/v1
```

The API is rooted at `MvxFileTransfer`; the workbench uploads only to the
`FileImport` folder. It uses `POST` to create, `PUT` only after an explicit
replace confirmation, and `DELETE` only for the explicit cleanup action. It
never triggers EVS100 automatically.

Please confirm or grant:

1. **Roles** — the signed-in user (`MATBRO25`) or the approved integration user
   needs `M3BE-FileAdmin` to view, upload, and delete files in
   `MvxFileTransfer`. `M3BE-FileViewer` is read-only and cannot upload.
2. **ION API entitlement** — the Authorized App must be allowed to call the M3
   BE Files API (`M3/foundation-rest/file-management/v1`) in addition to the M3
   MI API.
3. **Filename and `409` behavior** — confirm that `POST /file/FileImport/<name>`
   returns `409` when the name exists, that the existing file is unchanged, and
   that `PUT /file/FileImport/<name>` is the only supported replace path.
4. **Retention** — confirm how long files in `MvxFileTransfer/FileImport` are
   retained for this tenant and whether CFT cloud storage changes that period.
5. **Execution identity** — confirm the M3 user recorded for an interactive SSO
   upload and for a backend-service upload. The receipt records the
   authenticated ION API identity, the human operator, and the approver
   separately.
6. **Size and content limits** — confirm the supported upload size and whether
   `text/csv` is accepted; the release writes at most 10,000 rows and 10 MiB.

The workbench verifies every upload with `GET /files/FileImport`, records the
list metadata, and never claims row-level success. EVS100 option 20 is run
manually, and review remains in EVS110 plus the target program (MNS320/CRS420).

**Observed on 2026-11-30:** after interactive sign-in as `MATBRO25`, the list
request returned **HTTP 403**:

```text
ION API denied access to M3 BE file transfer. The account needs M3BE-FileAdmin
on MvxFileTransfer; M3BE-FileViewer is read-only.
```

No file was created. The check is recorded in the pilot project as
`evidence/9844345d-d171-4a73-8688-f47bec5f1308/remote-check.json`.

### Copy-paste request for the file API role

> Hello,
>
> The M3 Migration Workbench can now upload the approved EVS100 CSV through the
> M3 BE Files API, but the file-list check for the development tenant
> `ICSGDENA002_DEV` returned HTTP 403 for the interactive user `MATBRO25`:
>
> `ION API denied access to M3 BE file transfer. The account needs
> M3BE-FileAdmin on MvxFileTransfer; M3BE-FileViewer is read-only.`
>
> Please grant `M3BE-FileAdmin` on `MvxFileTransfer` to `MATBRO25` for this
> development work, or tell us which approved integration user should perform
> the upload. Please also confirm that the Authorized App is entitled to the M3
> BE Files API (`M3/foundation-rest/file-management/v1`), that `POST` returns
> `409` without overwriting an existing file, the CFT retention period for
> `FileImport`, and the M3 user recorded for interactive-SSO uploads.
>
> The workbench only writes to `MvxFileTransfer/FileImport`; it does not write
> M3 business data through Add/Change MI. EVS100 option 20 remains manual.
>
> Thank you.

---

## How to tell which kind of file you have

Do not open the file in a chat or paste its contents. These non-secret markers
are enough to identify the registration:

| Marker | Authorization Code app | Backend Service app |
|---|---|---|
| `ru` (redirect URI) | Present, often `http://localhost:8080` | Absent |
| `oa` (authorization path) | `authorization.oauth2` | Not used for the token call |
| `saak` / `sask` | Absent | Present for the Password Credentials grant |
| Token `grant_type` | `authorization_code` | `client_credentials` or `password` |

A file that still contains a redirect URI is an Authorization Code app, even if
its filename says "backend" or it was downloaded from the same ION API page. The
app registration type is what the authorization server enforces.

PowerShell check that prints only non-secret markers:

```powershell
$j = Get-Content .\your-file.ionapi -Raw | ConvertFrom-Json
[pscustomobject]@{
  Name = $j.cn
  TypeMarker = $j.dt
  AuthorizationPath = $j.oa
  RedirectUri = $j.ru
  HasServiceAccountKeys = [bool]$j.saak -and [bool]$j.sask
}
```

## Required app and access

### 1. Authorized App

- **Type:** Backend Service.
- **Grant:** Client Credentials where available; otherwise Password Credentials.
- **Not:** Authorization Code, Web, or Mobile.
- **Suggested name:** `M3MIGRATION_WORKBENCH_DEV` (or the tenant's naming standard).

**Download the credential correctly.** On the app row, choose **Download
Credentials → Create Service Account**, enter the M3 integration user name, and
download. A backend-service file for the password grant must contain `saak` and
`sask`. A download without a service account has only `ci`/`cs`; the app then
tries `client_credentials`, which older tenants reject with
`Expected one of authorization_code`. If **Create Service Account** is not
offered, the app was created as a Web app; recreate it as Backend Service.

### 2. API entitlement

The app calls the tenant-scoped M3 MI route:

```text
https://mingle-ionapi.inforcloudsuite.com/ICSGDENA002_DEV/M3/m3api-rest/v2/execute/<program>/<transaction>
```

The Authorized App must be allowed to call the tenant's **M3 API**. The workbench
does not call any other ION API service.

### 3. M3 integration user (read-only)

A dedicated user is preferred over a named consultant so the audit trail is
stable. Requested access:

| Purpose | Program | Transaction | Access |
|---|---|---|---|
| Connection / context check | `MNS150MI` | `GetUserData` | Read |
| MI input metadata | `MRS001MI` | `LstAdtFieldInf` (`TRTP=I`) | Read |
| Customer existence check | `CRS610MI` | `GetBasicData` | Read |
| Customer list from number | `CRS610MI` | `LstByNumber` | Read — verified 2026-11-30 |
| Supplier existence check | `CRS620MI` | `GetBasicData` | Read — verified 2026-11-30 |
| Item basic check | `MMS200MI` | `GetItmBasic` | Read — verified 2026-11-30 |
| Item list from number | `MMS200MI` | `LstItmByItm` | Read — verified 2026-11-30 |
| Item facility check | `MMS200MI` | `GetItmFac` | Read — verified 2026-11-30 |
| Item warehouse check | `MMS200MI` | `GetItmWhsBasic` | Read — verified 2026-11-30 |
| Product structure check | `PDS001MI` | `Get` (`FACI`+`PRNO`+`STRT`) | Read — verified 2026-11-30 |
| Product structure list | `PDS001MI` | `List` | Read — verified 2026-11-30 |

The workbench now declares exactly these reads in the target templates. It never
calls `Add*`, `Upd*`, `Dlg*`, `Dlt*`, or any other write transaction. The two
marked "confirm" are provisional until MRS002 shows the name on this tenant; the
other names are standard M3 MI read transactions, which does not by itself grant
tenant authorization.

### 4. Confirmations

- Non-production **company**, **division**, and **language**.
- Whether `MRS001MI/LstAdtFieldInf` varies by division or language in this tenant.
- The exact CRS610MI / CRS620MI / MMS200MI / PDS001MI read transaction names and
  their key fields. `MMS200MI/LstItmByItm` and `PDS001MI/List` are the list names;
  `PDS001MI/Get` requires `FACI`, `PRNO`, and `STRT` in this tenant, even though
  the Infor page marks `STRT` optional.
- The `maxrecs` cap and whether paging uses `_start`/`_rows` or another cursor.
- Which M3 user is recorded for API reads.
- Whether the tenant's ION API issues `client_credentials` backend-service files
  or service-account `saak`/`sask` files.

---

## Delivery and secret handling

- Do **not** paste the `.ionapi` contents into chat, email, a ticket, or source
  control.
- Put the file on the workstation or an approved secure share and provide only
  the path.
- `.ionapi` files are gitignored in this repository.
- The app keeps the client secret and service-account keys in memory only. It
  remembers the file path in the app-local data directory and never returns the
  secret to the frontend, logs, project files, or installer.
- Access tokens are memory-only; no refresh token or SSO cookie profile is
  persisted on the release path.

---

## Acceptance check once the file is available

1. **Load** — Settings → load the `.ionapi`; the summary shows app name, host,
   tenant, grant type, and a masked client ID. No secret is displayed.
2. **Connect** — test connection; `MNS150MI/GetUserData` returns the integration
   user, company, division, language, and date format.
3. **Bind and refresh** — bind a project to the confirmed company; refresh MI
   metadata for a target; confirm the snapshot hash, scope line, and live field
   rules (for example `ITNO` length/required) in Reference.
4. **Read lookup** — query a known customer and supplier by key; confirm paged
   results, empty state, permission error, and that no write call is made.
5. **Offline** — restart without the network; the cached snapshot still validates.
   Clear the cache; validation becomes stale and the template fallback is shown.

## What this unblocks

- **Slice 6:** real `MRS001MI/LstAdtFieldInf` capture, live-vs-template contract
  resolution, and offline cache verification against the tenant.
- **Slice 7:** target-scoped `Lst`/`Get` lookup with tenant-approved read
  transactions and paged, session-only results. The Reference surface is
  implemented and every declared read is live-verified; the denial and
  post-EVS100 checks remain.
- **Slice 8/9:** the approval gate and upload path still land after these; the
  read access does not grant write access.
