# Workbench display and workspace tabs

**Date:** 2026-11-30
**Scope:** cross-cutting UI accessibility, after Slice 9

## Problem

The workbench used a dense type scale (many labels at 6.5–9 px) and opened
Source, Plan, Map & validate, and Approve & upload as centered modal panels
capped around 860–980 px wide. On a laptop display that made the text hard to
read and the working area smaller than the app window.

## Change

### Text size (superseded 2026-12-01)

The temporary **Text** zoom control was removed. It scaled the whole WebView
layout while the underlying type scale stayed at 6.5–10 px, so labels were still
too small at 100% and headings grew unnecessarily. The workbench now uses a
fixed type scale with a 12 px (9 pt) floor; see `docs/ui-polish-results.md`.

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
  top bar and workspace tab remain reachable.
- Tauri window: Plan and Approve & upload open as full-page tabs with the target
  run in the nav and no scrim.
- Installer rebuilt and smoke-tested:
  - `M3 Migration Workbench_0.1.0_x64-setup.exe`
  - Size: 69,884,333 bytes (66.65 MiB)
  - SHA-256: `ABC9063B9F2A4E0E5EC6058337149ED65A81DD576B6AFDD733025566E170ECC0`

## Limits

- The app-wide zoom was removed on 2026-12-01; text size now follows the fixed
  utility scale and Windows display scaling.
- Data tables still scroll horizontally on narrow windows.
