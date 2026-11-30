# AgriTST tenant request — desktop credential for the M3 Migration Workbench

**Date:** 2026-11-30
**Tenant:** `HMWFYQCQWGXQLWNY_TST`
**ION API host:** `https://mingle-ionapi.eu1.inforcloudsuite.com`
**Purpose:** connect the workbench to the AgriTST tenant for live MI
metadata and the Slice 9 FileImport upload check.

This document requests a credential for one test tenant. The workbench itself
is tenant-neutral: the ION host and tenant come from the loaded `.ionapi`, the
company from the project binding, and the division from each target run. No
tenant is compiled into the app or used as a default.

## Why the current file cannot be used

`AgriTST.ionapi` is an **Authorization Code** app named
`Coleman DA Microsoft Teams`. Its registered redirect is:

```text
https://mingle-alb-cskmsbotsvc.inforcloudsuite.com/cskmsbotsvc/auth/web/redirect
```

That is a remote callback owned by another service, not a loopback callback on
this workstation. The desktop workbench starts its own local callback listener
and therefore rejects the file with:

```text
Interactive sign-in requires a loopback redirect URI (localhost or 127.0.0.1)
registered to this desktop app. The selected file uses
https://mingle-alb-cskmsbotsvc.inforcloudsuite.com/cskmsbotsvc/auth/web/redirect.
```

Editing `ru` in the downloaded file does not help: the authorization server
checks the redirect against the registered Authorized App. A new registration
is required.

## Preferred request: backend service

A backend-service credential avoids the browser callback entirely and gives the
pilot a stable execution identity.

> Please create a **Backend Service** Authorized App in ION API for the
> `HMWFYQCQWGXQLWNY_TST` tenant:
>
> - **Name:** `M3MIGRATION_WORKBENCH_TST` (or the tenant naming standard).
> - **Grant:** Client Credentials if supported; otherwise Password Credentials
>   with a dedicated M3 service account (the `.ionapi` must contain `saak` and
>   `sask`).
> - **API access:** the tenant's M3 API
>   (`.../M3/m3api-rest/v2/execute/...`) and the M3 BE Files API
>   (`.../M3/foundation-rest/file-management/v1`).
> - **M3 access:** the service user needs `MNS150MI/GetUserData`,
>   `MRS001MI/LstAdtFieldInf` (`TRTP=I`), and `M3BE-FileAdmin` on
>   `MvxFileTransfer`. No Add/Change MI access is needed.
> - **Company / division / language:** confirm the non-production context to
>   use. The development work used company `750`, division `AAA`, language
>   `GB`, but the TST tenant may differ.
> - **Delivery:** place the `.ionapi` on the workstation or an approved secure
>   share and send only the path. Do not email or chat the file contents.
>
> Please also confirm:
>
> 1. That the app is entitled to both the M3 API and the M3 BE Files API.
> 2. That `POST /file/FileImport/<name>` returns `409` without overwriting an
>    existing file, and that `PUT` is the supported replace path.
> 3. The CFT retention period for `MvxFileTransfer/FileImport`.
> 4. The M3 user recorded for API uploads and for manual EVS100 option 20.
> 5. The upload size limit and whether `text/csv` is accepted.
>
> The workbench only writes to `MvxFileTransfer/FileImport`; it does not write
> M3 business data through Add/Change MI. EVS100 option 20 remains manual.

## Alternative: interactive app with a loopback redirect

If the tenant requires interactive SSO, create an **Authorization Code** app
with this exact redirect URI:

```text
http://localhost:8080
```

The workbench uses `localhost:8080` for the existing development SSO flow. The
app should expose the M3 API and M3 BE Files API, and the signed-in user needs
`M3BE-FileAdmin` on `MvxFileTransfer` (`M3BE-FileViewer` is read-only). The
downloaded `.ionapi` must contain `oa` (the authorization path) and `ru`
(`http://localhost:8080`). Custom schemes and remote callbacks are not
supported by this desktop app.

## Acceptance check

1. **Load** — Settings accepts the `.ionapi` and shows host, tenant, grant type,
   and a masked client ID.
2. **Connect / sign in** — the connection returns the AgriTST user, company,
   division, and language.
3. **Bind** — bind a project to the AgriTST tenant and company; refresh MI
   metadata for one target.
4. **File list** — `Check remote file` returns the `FileImport` listing without
   a `403`.
5. **Upload** — upload the approved MMS200 CSV, verify the list metadata, and
   record `upload.json`.
6. **Cleanup** — delete the test file only through the explicit cleanup action
   and verify `cleanup.json`.

## Secret handling

- Do not paste the `.ionapi` contents into chat, email, a ticket, or source
  control.
- `.ionapi` files are gitignored.
- Secrets stay in the file and in Rust memory; only the path and non-secret
  tenant/client metadata are remembered.
- Access tokens are memory-only. Interactive SSO uses an ephemeral WebView2
  profile that is removed when the sign-in window closes.
