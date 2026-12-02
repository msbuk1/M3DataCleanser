# UI polish: readable type, fixed frame, and compact plan actions

**Date:** 2026-12-01
**Branch:** `prototype/cleansing-plan`
**Scope:** cross-cutting UI after the Slice 7 live checks

## Problems

- The type scale still used 6.5–10 px labels and table text. The temporary
  WebView zoom made the layout larger without fixing the underlying sizes, and
  it scaled headings and spacing along with the text.
- The shell grew with its content, so a long workspace pushed the whole app
  taller than the window. Paging controls at the top of a table scrolled out of
  view while the user was reading rows.
- The Plan workspace used a permanent left palette for twelve cleansing
  actions. It consumed 202 px of width even after a plan was built.

## Changes

### Type and controls

- Removed the **Text** zoom control, the `ui_set_zoom` Tauri command, its
  registrations, and the `localStorage` preference.
- Applied a fixed utility scale to the main UI: no text is below **12 px
  (9 pt)**; body and table text is 12–13 px, labels 12 px, and headings keep
  their existing hierarchy (19–28 px).
- Reflowed the top bar for the larger labels; the brand text collapses at
  narrower widths and the project/tenant context wraps instead of clipping.

### Fixed app frame and table paging

- The shell is now `100vh` with the top bar fixed. The project, Reference, and
  Settings surfaces scroll inside `main`; workspace panels fill the remaining
  height and own their scrolling.
- Source, Plan, Map & validate, and Approve & upload page shells now stretch the
  panel to the frame (`flex: 1; min-height: 0`).
- The Source preview is a flex column: the row range and Previous/Page/Next
  controls stay fixed, the table scrolls inside its own pane, and the footnote
  stays at the bottom.
- M3 record pagination moved from below the table to the result header, so Next
  page / Start over are reachable without scrolling the table.

### Plan actions

- Removed the left action palette and the action dropdown from the Plan steps
  header.
- The **Step inspector** is now the left column. It contains the add form
  (**Field**, **Action**, **Add to plan**) and, below it, the editor for the
  selected step. Adding a step selects it immediately for editing.
- Plan steps occupy the middle column; Trace / Preview / Tables stay on the
  right. The columns are 25% / 25% / 50% of the workspace.

### Trace focus

- Clicking a plan step switches the trace column to that step's field. If the
  plan is clean and already applied, the trace for the new column is generated
  automatically; if the plan has unsaved edits, the trace column still follows
  the step and the user applies when ready.
- A trace now includes only the stages that target the selected field, plus
  table operations that actually remove rows. Steps on other fields no longer
  appear.
- The trace metadata carries a format version so an older all-stages cache is
  regenerated instead of shown.
- Python tests cover both directions: an `ITNO` trace includes trim and a row
  dedupe, not the `CODE` mapping; a `CODE` trace includes the mapping and the
  dedupe, not the `ITNO` trim.

### Customer context and optional DIVI

- `DIVI` no longer blocks validation when it is not a required contract field.
- For Customer targets, `DIVI` is always written blank; the division input is
  hidden and the saved-context notice says customers use a blank division.
- The CUNO policy error now names the two valid choices: map CUNO, or switch
  Customer identity to **Direct legacy number** to use the legacy column. The
  policy selector is wider, and a hint explains explicit mode.

### Whitespace actions

Research against the legacy `app/core/transforms.py` and the Rust/Python plan
executor confirmed that the legacy trim step already supported edge trimming
and `collapse_inner` (`\s+` → one space). The workbench now exposes that
behaviour directly:

- **Trim whitespace** — both edges (or leading/trailing), optional collapse.
- **Collapse spaces** — `mode: none` plus `collapse_inner`; turns repeated
  spaces and tabs into one space without trimming the ends.
- **Remove all spaces** — a find/replace preset using regex `\s+` and an empty
  replacement; removes spaces, tabs, and line breaks.

The Plan step inspector now offers **No edge trim** for trim steps. Rust plan
validation accepts `mode: none`; the Python adapter already treated unknown
modes as no trim and is covered by a new test.

## Verification

- `npm run check`: 0 errors, 0 warnings.
- `npm run build`: passes.
- `cargo test`: **138 passed** (one new DIVI/customer test).
- `python -m pytest`: **129 passed** (one new whitespace test).
- Live CRS610 validation: the DIVI error is gone and the division control is
  hidden for the customer target; 197 errors remain (CUNO policy, two required
  columns, and mapped STAT/PHNO/MAIL data issues).
- Dev WebView at 1536×794 CSS px: document width equals viewport width, shell
  and panel fill the frame; the Plan grid measures 384 / 384 / 768 px
  (25% / 25% / 50%).
- Dev WebView at 900×600 CSS px: no horizontal document overflow; the top bar,
  Source pager, and Plan columns remain usable.
- No installer rebuild was run; the last packaged installer is unchanged.

## Limits

- This is a typography and frame fix, not a redesign of every surface. Dense
  tables still scroll horizontally on narrow windows.
- The add form and the selected-step editor share the left inspector column; a
  long step editor scrolls inside that column.
