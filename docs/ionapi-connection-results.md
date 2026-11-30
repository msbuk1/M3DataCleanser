# ION API connection results (historical prototype)

> **Historical prototype result.** This verified the interactive SSO development flow. Release 1 now supports interactive SSO with an ephemeral WebView2 profile, alongside backend-service credentials; see `BUILD_PLAN.md` Slice 6 and issue #11. The read-only MI findings and tenant URL behavior remain valid.

**Date:** 2026-11-28  
**Environment:** `ICSGDENA002_DEV`  
**Authorized App file:** `Odin_SDK_DEV.ionapi`  
**Status:** verified read-only connection in the development prototype

## Verified flow

1. The user selects an administrator-provided `.ionapi` file.
2. Rust reads the registration without returning its client secret to the frontend.
3. The app opens the ION API SSO flow in a dedicated WebView2 profile.
4. ION redirects to the exact registered URI, `http://localhost:8080`.
5. Rust captures the bearer token from the redirect fragment and keeps it in memory.
6. Rust calls the M3 MI endpoint through ION API.

Confirmed user context:

| Field | Value |
|---|---|
| User | `MATBRO25` |
| Company | `750` |
| Division | `AAA` |
| Probe | `MNS150MI/GetUserData` |
| ION API host | `https://mingle-ionapi.inforcloudsuite.com` |

## Important fixes found during validation

- The SSO server rejected a normalized redirect URI ending in `/`. Rust now sends the exact string from the `.ionapi` file.
- The ION tenant base now keeps its trailing slash, so MI paths remain under `/ICSGDENA002_DEV/`.

## Tests

`cargo test` covers:

- parsing the `.ionapi` registration
- building the implicit authorization URL with the exact redirect URI
- extracting and expiring bearer tokens from the redirect fragment
- OAuth error reporting
- building the tenant-scoped ION M3 MI URL

## Remembered connection (development prototype only)

- The prototype saves only the selected `.ionapi` file path in its local config.
- A dedicated persistent WebView2 profile retains the tenant SSO cookies, so a later launch can complete the redirect without asking for credentials again.
- The `.ionapi` file remains the single source of the client registration and secret.
- **Forget** clears the saved path, the in-memory token, and the SSO profile.
- This persistent SSO profile is **not** the release model. Release interactive SSO uses an ephemeral profile that is removed when the sign-in window closes, and keeps only a non-secret `.ionapi` path.

## Security boundaries

- `.ionapi` files are gitignored and must not be committed.
- The client secret is not stored in application state, logged, or sent to the frontend.
- The bearer token is held in memory only.
- The SSO cookie profile is protected by the Windows user account, not by a separate application secret.
- The prototype is compiled only in development builds.

## Remaining work

The connection proves authentication and M3 MI access in the development prototype. The migration workflow and the production backend-service path are now planned in `BUILD_PLAN.md`; the next implementation step is the workbench shell and project lifecycle in Slice 1.
