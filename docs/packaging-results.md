# Windows packaging results (historical)

> **Historical result.** This was recorded on the deleted `prototype/tauri-vertical-slice` branch. The measurements and pending checks remain valid, but the current delivery plan is the vertical-slice plan in `BUILD_PLAN.md`.

- **Date:** 2026-11-27
- **Branch:** historical prototype branch, folded into `main`
- **Target:** Windows 10/11 x64
- **Installer:** NSIS, per-user, unsigned

## Build result

`npm run tauri build` completed successfully.

| Artifact | Size | SHA-256 |
|---|---:|---|
| `M3 Data Cleanser_0.1.0_x64-setup.exe` | 64.49 MiB | `5048050E0F8223914983BFCC66C317038D35E61DB588DEA011AB6B15C7C17752` |
| `m3-data-cleanser.exe` | 18.33 MiB | `CC9DF8460449105BA49C1A9A729ADF40D6F38504086C078D3F2056154F703AEA` |
| `data-cleanser.exe` | 60.62 MiB | `CCF0396D493A44C68297A9746C8011B82A5EE008714D3E6BE54A5814D88767F3` |

Machine-readable report: `.build/bundle-report.json`.

## Installed layout

```text
%LOCALAPPDATA%\M3 Data Cleanser\
├── m3-data-cleanser.exe
├── data-cleanser.exe
├── uninstall.exe
└── _up_\
    └── samples\
        └── items.csv
```

The per-user install does not require administrator rights.

## Local smoke test

Passed on the development machine:

1. Silent NSIS install.
2. Main executable and Python sidecar present.
3. Sample resource present.
4. Application window opened.
5. **Load sample** completed through the installed Python sidecar.
6. Rust/Polars returned:
   - 6 rows
   - 5 columns
   - 4 expected issues
   - 9 ms inspection time
7. Silent uninstall completed.

Commands:

```powershell
npm run sidecar
npm run tauri build
npm run bundle:inspect
npm run bundle:smoke -- -InstallerPath .\src-tauri\target\release\bundle\nsis\M3DataCleanser-setup.exe
```

An additional installed-app test used WebView2 remote debugging to click **Load sample** and inspect the rendered result.

## Defect found and fixed

The first installed-app test failed because Tauri reported the install root as the resource directory, while the sample was stored under `_up_\samples`.

`inspect_sample` now checks both:

```text
<resource_dir>\samples\items.csv
<resource_dir>\_up_\samples\items.csv
```

The installer was rebuilt and the installed sample test passed.

## Sidecar decision

Keep the **one-file sidecar** for the next milestone.

Reasons:

- It bundles cleanly through `externalBin`.
- The persistent worker removes repeated startup cost.
- Warm file load measured about 0.104 seconds.
- Cold one-file startup measured about 5.5 seconds from a local temp path.
- The complete installer is 64.49 MiB.

A one-directory sidecar may improve cold start, but it adds resource-bundling and installed-layout complexity. Revisit only if cold startup fails the release target on a clean VM.

## Packaging status

**Local packaging proof: passed.**

Still pending:

- Clean Windows VM with no Python, Rust, or Node.js.
- WebView2-absent installation test.
- Windows 10-specific test.
- Authenticode signing.
- Final cold-start measurement on the reference VM.

Packaging should not be marked fully complete until the clean-VM test passes.
