# ION API connection results

**Date:** 2026-11-28  
**Environment:** `ICSGDENA002_DEV`  
**Authorized App file:** `Odin_SDK_DEV.ionapi`  
**Status:** verified read-only connection

## Verified flow

1. The user selects an administrator-provided `.ionapi` file.
2. Rust reads the registration without returning its client secret to the frontend.
3. The app opens the ION API SSO flow in an incognito webview.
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
- A malformed CSRF token could previously produce an opaque `builder error` on the legacy browser-session path. CSRF tokens are now validated before use, with a descriptive failure.
- The ION tenant base now keeps its trailing slash, so MI paths remain under `/ICSGDENA002_DEV/`.

## Tests

`cargo test` covers:

- parsing the `.ionapi` registration
- building the implicit authorization URL with the exact redirect URI
- extracting and expiring bearer tokens from the redirect fragment
- OAuth error reporting
- building the tenant-scoped ION M3 MI URL
- the legacy CSRF header regression

## Security boundaries

- `.ionapi` files are gitignored and must not be committed.
- The client secret is not stored in application state, logged, or sent to the frontend.
- The bearer token is held in memory only.
- The prototype is compiled only in development builds.

## Remaining work

The connection proves authentication and M3 MI access. The next step is a read-only MI List transaction that writes a canonical Parquet table with `src_row`.
