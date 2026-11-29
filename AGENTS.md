# AGENTS.md

This repository contains the legacy Python M3 migration app, the Tauri migration prototype, and the Wayfinder product-direction map.

## First move

Before proposing product scope, architecture changes, or implementation phases:

1. Read the [Wayfinder map](https://github.com/msbuk1/M3DataCleanser/issues/1) and its open child issues.
2. Treat the map as the canonical product-direction record. Do not restate or silently change its decisions in code or docs.
3. Use the `wayfinder` skill for product-direction work. Use the `grilling` and `domain-modeling` skills for decision tickets.

`BUILD_PLAN.md` predates the Wayfinder direction. It is historical context until rewritten from the map’s decisions; do not execute its phases as the current plan.

## Questions

Ask the user **one decision at a time**, in plain English.

- Always use the `question` tool with concrete options.
- Put the recommended option first and label it **`(Recommended)`**.
- Give each option a short plain-language explanation of the trade-off.
- Do not ask the user for facts that the code, docs, or tools can establish.
- Do not ask the user to paste credentials or secrets.

## Repository layout

| Path | Role |
|---|---|
| `app/` | Legacy Python/PySide6 migration application and behavioral reference |
| `tests/` | Python domain and workflow tests |
| `templates/` | Curated M3 target definitions and code tables |
| `src/` | Svelte 5 frontend for the Tauri product direction |
| `src-tauri/` | Rust/Tauri shell, domain core, and ION API prototype |
| `python_adapter/` | Persistent pandas/openpyxl sidecar |
| `docs/` | Research and delivery notes |
| `scripts/` | Build, bundle, and smoke-test scripts |

## Direction

- The product direction is the **M3 Migration Workbench**: a consultant-facing migration-preparation and governed-handoff tool.
- Converge on the Tauri shell. Rust owns application state and domain rules; Python remains only where pandas/openpyxl is strongest.
- The Python app is a parity reference and contains valuable behavior, but it is not the future product shell.
- Do not add AI/Copilot behavior unless the Wayfinder map explicitly changes the release boundary.

## Architecture rules

- `Session` owns the open source, cleaning state, mapping, validation, and migration set.
- `Targets`, `Codes`, `Issues`, and `MigrationSet` are single-owner Rust modules.
- The Python adapter owns file reading, pandas recipes, and Excel writing only.
- Large tables move through Parquet, never command JSON.
- Every canonical table has `src_row: Int64` as its first column. `src_row` is assigned once from the source and survives cleaning, mapping, validation, and export.
- The frontend receives previews/pages, not entire tables.
- Keep the adapter seam narrow and explicit.
- Prefer a small deep module over spreading one rule across Rust, Svelte, and Python.

## M3 connectivity and secrets

- ION API authentication uses an administrator-provided `.ionapi` file. The client secret stays in that file and must never be logged, returned to the frontend, or committed.
- `.ionapi` files are gitignored.
- Bearer tokens stay in memory; caches and remembered paths go in the app-local data directory.
- MI input metadata is the mapping authority. MDP table metadata is advisory physical context.
- Metadata and table caches must be tenant-scoped and usable offline; never reuse another tenant’s cache.
- Human approval is required before every upload. The app never writes M3 business data through Add/Change MI.

## Checks

Run the relevant checks before declaring work complete.

```powershell
python -m pytest
npm.cmd run check
npm.cmd run build
cargo test --manifest-path src-tauri/Cargo.toml
```

If the Tauri dev app is running and holds the Cargo target lock, use an isolated target directory:

```powershell
$env:CARGO_TARGET_DIR = ".build/cargo-test"
cargo test --manifest-path src-tauri/Cargo.toml
```

Packaging and prototype commands:

```powershell
npm.cmd run sidecar
npm.cmd run prototype:connection
npm.cmd run tauri build
```

## Working style

- Read the relevant module and its tests before editing.
- Keep changes consistent with the surrounding naming, style, and ownership rules.
- Add or update tests for domain behavior and regressions.
- Preserve user work; investigate unfamiliar files before deleting or overwriting them.
- Do not commit generated builds, caches, `.ionapi` files, or secrets.
- Commit only when asked. Do not force-push or rewrite published history.
