# M3 Data Cleanser — Tauri 2 vertical slice

This repository currently contains a **throwaway vertical slice** for Option B:

```text
Svelte frontend
  → Tauri command
  → Rust-owned inspection
  → Python pandas adapter
  → canonical Parquet with src_row
  → Rust/Polars validation
  → 100-row preview
```

It proves the cross-language seam and the Windows packaging path. It is not yet the full M3 cleansing application.

Phase 1 packaging results are recorded in `docs/phase1-results.md`.

## Prerequisites

- Windows 10/11 x64
- Node.js LTS
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools with **Desktop development with C++**
- Python 3.11+ with `python_adapter/requirements.txt`

## Run

```powershell
python -m pip install -r python_adapter/requirements.txt
npm install
npm run slice
```

`npm run slice` builds the Python sidecar with PyInstaller, names it for the Rust target triple, and starts Tauri.

Use **Load sample** or open any CSV. The sample intentionally contains a duplicate key, a blank key, and an overlong description so the Rust validation path is visible.

## Experimental cloud M3 connection

Development builds include a throwaway browser-session connection prototype:

```powershell
npm run prototype:connection
```

Enter the cloud M3 tenant URL, open the embedded sign-in window, and sign in there. **Test M3 connection** then calls `MNS150MI/GetUserData` with cookies from that webview. The password is not passed through Svelte, stored, or logged; the sign-in window is incognito and its session is discarded when closed.

This is an unverified integration spike, not a production ION API authentication implementation. It is hidden in release builds. See `docs/m3-h5-sdk-api-research.md` for the supported ION API path and remaining administrator requirements.

## What the slice proved

- Python reads CSV and writes canonical Parquet with an explicit `src_row` column.
- Rust/Polars reads the Parquet, validates it, and returns only a 100-row preview.
- The sidecar is a persistent supervised worker: pandas import cost is paid once.
- Measured on this machine: cold PyInstaller one-file startup was about 5.5 seconds from a local temp path; a warm second file load through the running worker was 0.104 seconds.
- The sample produces 6 rows, 5 columns, and 4 expected issues: two duplicate-key rows, one overlong description, and one blank key.

The remaining packaging question is whether to keep the simpler one-file sidecar or move to a one-directory sidecar bundled as resources for faster cold start.

## Checks

```powershell
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

## Phase 1 packaging

```powershell
npm run sidecar
npm run tauri build
npm run bundle:inspect
```

`bundle:inspect` writes `.build/bundle-report.json` with installer, executable, and sidecar sizes plus SHA-256 hashes.

For a clean-VM install/launch/uninstall smoke test:

```powershell
npm run bundle:smoke -- -InstallerPath .\src-tauri\target\release\bundle\nsis\M3DataCleanser-setup.exe
```

## Packaging decisions locked for release 1

- Windows 10/11 x64 only
- NSIS, per-user install
- WebView2 `downloadBootstrapper`
- Python sidecar bundled with `externalBin`
- No auto-updater yet
