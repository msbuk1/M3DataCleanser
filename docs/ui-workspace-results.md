# Workbench display and workspace tabs

**Date:** 2026-11-30
**Scope:** cross-cutting UI accessibility, after Slice 9

## Problem

The workbench used a dense type scale (many labels at 6.5–9 px) and opened
Source, Plan, Map & validate, and Approve & upload as centered modal panels
capped around 860–980 px wide. On a laptop display that made the text hard to
read and the working area smaller than the app window.

## Change

### Text size

- Added a **Text** control to the top bar: 100%, 115%, 125%, 150%, 175%.
- Default is **125%** for a readable baseline.
- The main window starts maximized (with a 1280×800 restore size), so the
  full-page workspaces use the available screen.
- The control uses the native WebView zoom (`ui_set_zoom` → `set_zoom`), so
  layout, viewport units, and text scale together.
- The choice is stored in `localStorage` and re-applied on startup.
- The top bar wraps and the brand text collapses at narrower effective widths,
  so the control and the Save/Close actions stay reachable.

### Full-page workspaces

- **Source**, **Plan**, **Map & validate**, and **Approve & upload** now open
  as full-page workspace tabs in the main content area.
- The top nav shows the active workspace and its target run; the back button
  (“← Project”) or the tab’s close control returns to the project.
- The work area fills the window below the top bar; panel headers wrap their
  action buttons instead of clipping them.
- The modal overlay/scrim is still available as the component default, but the
  app now passes `mode="page"`.

## Verification

- `npm run check`: 0 errors, 0 warnings.
- `npm run build`: passes.
- 114 Rust tests and 128 Python tests still pass.
- Layout screenshots at effective widths 819, 887, and 1242 CSS px confirm the
  top bar, text control, and workspace tab remain reachable.
- Tauri window: Plan and Approve & upload open as full-page tabs with the target
  run in the nav and no scrim.
- Installer rebuilt and smoke-tested:
  - `M3 Migration Workbench_0.1.0_x64-setup.exe`
  - Size: 69,884,333 bytes (66.65 MiB)
  - SHA-256: `ABC9063B9F2A4E0E5EC6058337149ED65A81DD576B6AFDD733025566E170ECC0`

## Limits

- This is an app-wide zoom, not a per-component typography rewrite. At 175% on
  a small window, data tables still scroll horizontally.
- The chosen text size is a workstation preference, not a project setting.
