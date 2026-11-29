# Slice 1 — Workbench shell and project lifecycle

**Date:** 2026-11-29  
**Branch:** `prototype/cleansing-plan` (uncommitted working tree)  
**Status:** local implementation and packaging verified; clean-VM, WebView2-absent, and signed-installer checks remain.

## Delivered

- **Project manifest** at `<project>/project.json` with schema version, project ID, name, timestamps, optional tenant binding, target runs, and an `evidence/` folder.
- **Project commands**: create, open, save, close, current, add target, recent projects.
- **Six-target catalogue** loaded from `templates/`; target IDs, friendly labels, load order, MI program/transaction, field counts, and required counts.
- **Workbench shell** with Project / Reference / Settings surfaces. The tenant connection is a Settings placeholder; Reference is read-only; Project is the migration workflow.
- **Recent projects** stored in app-local data, newest first, max ten, existing projects only.
- **Product identity**: window, installer, and shell show **M3 Migration Workbench**; the legacy Python app remains the reference oracle.
- **Release command path** no longer exposes the hard-coded sample inspection; the development connection/metadata/sample page moved to `/prototype/connection`.

## Verification

- `cargo test --manifest-path src-tauri/Cargo.toml`: **15 passed**.
- `npm.cmd run check`: clean.
- `npm.cmd run build`: passes.
- Running Tauri app, through WebView2:
  - create project;
  - add `MMS200_Basic`, `MMS200_Fac`, `MMS200_Whs`, `CRS610`, `CRS620`, `PDS001_Header`;
  - save, close, reopen;
  - recent projects list;
  - Project, Reference, Settings, and welcome views captured at 1008×680 viewport.
- Installer build:

| Artifact | Size | SHA-256 |
|---|---:|---|
| `M3 Migration Workbench_0.1.0_x64-setup.exe` | 62.27 MiB | `A219CDBE401E691F4FB4227EB9D79B63EBACC438E1CB7304B66CF5FA51057E35` |
| `m3-data-cleanser.exe` | 6.04 MiB | `0102975943E7CD3942D5F3870ED49B23DD0CF38AE80582BDEADB487B5BE1D500` |
| `data-cleanser.exe` (sidecar) | 60.62 MiB | `CDF1ECACBB956684940A482AD0F4484A88BFDB9BA85AD7AB1C340251F020F7E3` |

- Installed smoke test passed:
  - installed under `%LOCALAPPDATA%\M3 Migration Workbench`;
  - window title `M3 Migration Workbench`;
  - sidecar present;
  - sample resource present;
  - target catalogue present at `_up_\templates\CRS610.json`;
  - silent uninstall passed.

## Pending

- Clean Windows 10/11 VM with no Python, Rust, or Node.js.
- WebView2-absent installation test.
- Native folder-picker click-through (the Tauri commands were exercised directly; the dialog wiring is standard).
- Authenticode signing, or an explicit unsigned release note.
- Querying the installed app’s target list directly; the catalogue file is present and the parser is covered by the Rust test.

## Next

Slice 2 — source intake and initial profile: CSV/XLSX reading through the adapter, raw-source findings, `src_row` gaps, source hash/relink, and paginated preview.
