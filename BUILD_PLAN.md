# M3 Data Cleanser — Tauri 2 Build Plan

**Status:** implementation plan  
**Target:** Windows 10/11 x64, release 1  
**Architecture:** Option B — Rust domain core with a narrow Python/pandas adapter  
**Current branch:** `prototype/tauri-vertical-slice`

## 1. Objective

Replace the PySide6 desktop application with a Tauri 2 application while preserving the cleansing behavior already proven in Python.

The destination is:

```text
Svelte frontend
      │
      │ typed Tauri commands
      ▼
Rust Session
  ├── Targets
  ├── Codes
  ├── Issues
  ├── MigrationSet
  ├── Config
  └── validation / export orchestration
      │
      │ narrow adapter interface
      ▼
Python pandas adapter
  ├── CSV/Excel reading
  ├── recipe execution
  └── Excel writing
```

Rust owns application state and domain rules. Python remains only where pandas/openpyxl compatibility is valuable. Large tables move through temporary Parquet files, never through command JSON.

## 2. Locked decisions

- Windows 10/11 x64 only for release 1.
- Rust target: `x86_64-pc-windows-msvc`.
- NSIS installer, per-user installation.
- WebView2 `downloadBootstrapper`.
- Python sidecar bundled with Tauri `externalBin`.
- Persistent supervised Python worker; pandas import cost is paid once.
- Svelte 5 + TypeScript frontend.
- Polars for Rust-side scans, validation, joins, and CSV export.
- pandas/openpyxl inside the Python adapter.
- Canonical table contract: Parquet with an explicit `src_row` column.
- Frontend receives previews/pages, not entire tables.
- No auto-updater in release 1.
- ARM64, macOS, and Linux are deferred.

## 3. Current prototype evidence

The vertical slice currently proves:

- Svelte can invoke a Tauri command.
- Rust can supervise a persistent Python sidecar.
- Python can read CSV and write canonical Parquet.
- Rust/Polars can read that Parquet and validate it.
- Only a 100-row preview crosses into the webview.
- The sample produces 6 rows, 5 columns, and 4 expected issues.
- A warm second file load completes in about 0.104 seconds.
- Cold PyInstaller one-file startup is about 5.5 seconds from a local temp path.
- The sidecar executable is about 63.6 MB before installer compression.

The prototype is committed as `f63873f` on `prototype/tauri-vertical-slice`.

## 4. Architecture rules

### 4.1 Depth and locality

- `Session` is the single owner of the open file, recipe, mapping, validation result, and migration set.
- `Targets` is the single reader of template metadata.
- `Codes` is the single owner of synonym and code-domain vocabulary.
- `Issues` is the single issue record shape.
- `MigrationSet` owns load order and cross-target checks.
- The Python adapter owns pandas/openpyxl behavior only.

A change to a domain rule should require editing one Rust module, not the frontend and adapter together.

### 4.2 The adapter seam

The adapter interface is intentionally narrow:

```text
read_table(path, output_path) -> table_ref
apply_recipe(table_ref, recipe, output_path) -> { table_ref, issues }
write_excel(table_ref, path) -> written_path
ping() -> ready
```

Rules:

- One JSON request per stdin line.
- One JSON response per stdout line.
- Every request has an ID.
- Diagnostics go to stderr.
- The worker stays alive between requests.
- Rust supervises restart, timeout, cancellation, and shutdown.
- The frontend never receives shell or Python execution permissions.

### 4.3 Canonical Parquet contract

Every table produced by the adapter has:

- `src_row: Int64` as the first column.
- All source values stored as strings unless a later schema explicitly changes them.
- Normalized, unique, upper-case column names.
- Trimmed string values.
- No pandas index dependency.

`src_row` is assigned once when the source file is read and must survive recipes, mapping, validation, migration checks, and export.

### 4.4 Provisional Tauri command interface

```text
target_list()
target_get(name)

session_load(path, target)
session_preview(offset, limit)
session_profile(offset, limit)

recipe_add(step)
recipe_update(index, step)
recipe_remove(index)
recipe_move(index, delta)
recipe_apply()

mapping_suggest()
mapping_set(mapping)

session_validate()
session_export(directory?)

migration_add()
migration_check()
migration_export(directory)

settings_get()
settings_update(values)
ai_test(settings)
```

Commands remain thin. They validate input, call a Rust module, and return serializable results.

## 5. Delivery phases

## Phase 0 — Promote the prototype

**Goal:** preserve the proven seam before adding domain behavior.

Tasks:

- Keep the prototype on its branch.
- Add a short decision record for Option B.
- Record the measured sidecar startup and size.
- Confirm `npm run check`, `npm run build`, and `cargo test` pass.
- Create `main` from the validated scaffold only after Phase 1 packaging passes.

Acceptance criteria:

- Prototype branch is clean and reproducible.
- A fresh clone can build the frontend and Rust core.
- The vertical slice still loads the sample successfully.

---

## Phase 1 — Prove Windows packaging

**Goal:** prove that a normal Windows user can install and run the app without Python, Rust, or Node.js.

**Current status:** local build, install, installed sample load, and uninstall passed. See `docs/phase1-results.md`. Clean-VM and WebView2-absent tests remain pending.

Tasks:

1. Build the sidecar:

   ```powershell
   npm run sidecar
   ```

2. Build the unsigned installer:

   ```powershell
   npm run tauri build
   ```

3. Inspect the NSIS output and installed layout:

   ```powershell
   npm run bundle:inspect
   ```

   This writes `.build/bundle-report.json` with sizes and SHA-256 hashes.

4. Record installer, main executable, and sidecar sizes.
5. Test on a clean Windows 10/11 VM with no development tools:

   ```powershell
   npm run bundle:smoke -- -InstallerPath .\src-tauri\target\release\bundle\nsis\M3DataCleanser-setup.exe
   ```

6. Test with WebView2 present and absent.
7. Test install, launch, sample load, uninstall, and reinstall.
8. Test paths containing spaces and Unicode.
9. Decide whether to keep the one-file sidecar or move to a one-directory sidecar bundled as resources.

Acceptance criteria:

- `M3DataCleanser-setup.exe` is produced.
- The sidecar and sample resource are present after installation.
- The app launches and loads the sample on a clean VM.
- No Python installation is required.
- WebView2 installation behavior is correct.
- Uninstall removes the application and sidecar.
- The sidecar packaging decision is recorded.

**Do not begin the full domain port until this phase passes.**

---

## Phase 2 — Rust domain foundation

**Goal:** port the pure domain modules before adding more UI.

### 2.1 Issues

Create `src-tauri/src/domain/issues.rs`.

Port:

- `Issue`
- `Issues`
- `Kind`
- `Severity`
- default severity per kind
- full and legacy frame projections

Acceptance criteria:

- Table-driven Rust tests cover every kind.
- `error_cells()` counts distinct `(src_row, field)` pairs.
- Legacy ERRORS columns remain stable.
- Issues serialize cleanly through Tauri.

### 2.2 Codes

Create `src-tauri/src/domain/codes.rs`.

Port:

- domain aliases
- column-to-domain mapping
- canonical value lookup
- placeholder vocabulary
- tenant allowed-value lookup

Acceptance criteria:

- `FRANCE -> FR`, `USA -> US`, `EA -> PCS`, and `NET 30 -> NET30` match Python behavior.
- Unknown values remain unchanged.
- Golden fixtures prove Python/Rust parity.

### 2.3 Targets

Create `src-tauri/src/domain/targets.rs`.

Port:

- template loading
- target metadata
- `order`
- `defaults_key`
- declared `code_tables`
- required fields
- cross-check declarations
- tenant overrides

Acceptance criteria:

- All six templates load in the documented order.
- MMS200 defaults stay scoped to MMS200 targets.
- CRS/PDS targets receive no MMS defaults.
- Templates are bundled resources; tenant overrides live in app data.

---

## Phase 3 — Session, validation, and migration

**Goal:** make Rust the single owner of workflow state.

### 3.1 Session

Create `src-tauri/src/domain/session.rs`.

State:

- source path
- selected target
- raw table reference
- cleaned table reference
- recipe
- mapping
- mapped table reference
- validated table reference
- issues
- migration set

Rules:

- Changing data, recipe, mapping, or target invalidates validation.
- Export and migration insertion require a validated table.
- Opening another file resets current-file state but preserves the migration set.
- The frontend reads state after each command; no Qt-style signals are needed.

Acceptance criteria:

- End-to-end Rust integration test: load → recipe → map → validate → export.
- Mapping and recipe changes clear stale validation.
- Export before validation fails explicitly.
- Migration survives opening another file.

### 3.2 Validation

Create `src-tauri/src/domain/validation.rs`.

Port:

- required columns
- mandatory blanks
- length checks
- duplicate keys
- key-format rules
- code-table checks
- email validity
- canonical-value hints in bad-code messages

Acceptance criteria:

- The prototype sample produces the same four issues.
- `USA` produces a message naming `US`.
- `FRANCE` produces a message naming `FR` and the tenant-table gap.
- Derived values are validated after preparation.

### 3.3 MigrationSet

Create `src-tauri/src/domain/migration.rs`.

Port:

- member storage by target name
- load order from `Target.order`
- per-target validation
- structured cross-checks
- missing-parent warnings
- combined migration export

Acceptance criteria:

- Basic → Fac → Whs → PDS001 relationships execute from template data.
- A child without its parent produces a `skipped` warning.
- Composite keys such as `FACI+ITNO` work.
- Export writes one CSV per target plus `ERRORS_MIGRATION.xlsx`.

---

## Phase 4 — Expand the Python adapter

**Goal:** preserve pandas/openpyxl compatibility behind the existing seam.

Tasks:

1. Add `ping`.
2. Add `apply_recipe`.
3. Port all eight recipe operations.
4. Preserve `src_row` through every operation.
5. Add `write_excel`.
6. Add structured progress messages for long operations.
7. Add cancellation checks between recipe steps.
8. Add adapter restart/backoff behavior in Rust.
9. Keep protocol tests independent from Tauri.

Acceptance criteria:

- Existing Python recipe fixtures produce identical tables and issues.
- A dedupe does not renumber `src_row`.
- Bad recipe steps become `skipped` issues instead of crashing.
- Excel output matches the established ERRORS sheet shape.
- A killed worker can be restarted by Rust.

---

## Phase 5 — Replace the PySide6 workflow

**Goal:** deliver the complete user workflow in Svelte.

Tabs:

1. Preview
2. Cleanse
3. Mapping
4. Validation
5. Migration
6. Settings

Tasks:

- Virtualized preview and issue tables.
- Recipe editor with add/edit/delete/reorder/undo.
- Mapping dropdowns with target metadata.
- Severity filtering.
- Migration member table and combined issues.
- File dialogs through Tauri capabilities.
- Clear busy, error, and stale-validation states.
- Keyboard shortcuts for common actions.

Acceptance criteria:

- Every current PySide6 workflow has an equivalent path.
- The UI never receives a full large table.
- Preview pages remain responsive.
- Mapping changes visibly invalidate validation.
- Migration checks are understandable without reading logs.

---

## Phase 6 — Settings, AI, and export

### Settings

- Move settings to `%LOCALAPPDATA%\M3DataCleanser`.
- Store recent files in the Config module.
- Keep environment overrides read-only.
- Move the AI key to Windows Credential Manager before production release.

### AI

- Build `AiSettings` in Rust.
- Use `reqwest` for OpenAI-compatible requests.
- Pass settings into the AI module explicitly.
- Test with the values currently typed; do not save before testing.
- Keep sample truncation and privacy rules.

### Export

- Current target: `M3_READY`, `ERRORS`, `MAP`, `RECIPE`.
- Migration: one `M3_READY_<target>.csv` per member plus `ERRORS_MIGRATION.xlsx`.
- Strip `src_row` from user-facing exports unless explicitly requested.
- Write atomically where practical.

Acceptance criteria:

- Settings survive restart.
- A saved AI key is visible on the next launch.
- Test AI does not mutate settings.
- Export filenames and columns match the established contract.

---

## Phase 7 — Hardening and release 1

Tasks:

- Clean-VM install test.
- Long-path test.
- Unicode-path test.
- OneDrive-synced source test.
- Network-drive source test.
- Excel file-lock test.
- Sidecar crash/restart test.
- Large-file memory test.
- Upgrade and uninstall test.
- Add CSP restrictions.
- Add Authenticode signing when a certificate is available.
- Generate checksums for release artifacts.
- Write user documentation.

Acceptance criteria:

- All release-blocking tests pass on Windows 10 and 11.
- No development runtime is required on the target machine.
- The app fails clearly when the sidecar cannot start.
- The installer and both executables are signed, or the release is explicitly marked unsigned.
- Release notes and known limitations are written.

## 6. Testing strategy

### Rust unit tests

- Issues and severity rules.
- Code canonicalization.
- Target loading and scoping.
- Validation rules.
- Migration cross-checks.
- Session invalidation.

### Rust integration tests

- Temporary Parquet input.
- Load → validate → export.
- Migration export.
- Missing parent and missing key behavior.

### Python tests

- CSV normalization.
- Recipe parity.
- `src_row` preservation.
- Excel writing.
- Protocol framing and error responses.

### Contract tests

Golden fixtures shared across Python and Rust:

- source CSV
- canonical Parquet
- expected issues
- expected preview rows
- expected ERRORS sheet columns

### Frontend checks

- `npm run check`
- `npm run build`
- Table pagination and severity filters
- Busy/error/stale-state behavior

### Windows smoke tests

- Clean VM install.
- WebView2 absent/present.
- Sample load.
- Open CSV.
- Export.
- Uninstall/reinstall.

## 7. Performance targets

Targets to validate during Phase 1 and Phase 5:

- Cold application startup: under 10 seconds on the reference VM.
- Warm file load: under 1 second for the sample and representative extracts.
- 100-row preview response: under 200 ms after the table is loaded.
- No full-table JSON serialization.
- Memory growth remains bounded across repeated file loads.
- Large recipes report progress and remain cancellable.

If cold startup misses the target, move the sidecar to a one-directory resource bundle.

## 8. Security requirements

- Frontend capability grants file dialogs only.
- No shell execution permission is exposed to the webview.
- Rust validates all paths received from the frontend.
- Temporary Parquet files live under the Tauri app cache directory.
- Source files are never modified in place.
- No remote web content is loaded into the app.
- AI requests contain only headers and truncated samples.
- The AI key is not stored in plaintext for production.
- Release artifacts are signed when credentials are available.

## 9. Primary risks

| Risk | Mitigation |
|---|---|
| PyInstaller cold startup | Persistent worker; measure one-directory alternative |
| Large installer | Measure early; avoid offline WebView2 unless required |
| pandas/Polars semantic drift | Golden contract tests |
| Excel compatibility | Keep openpyxl behind the adapter |
| Sidecar crash | Rust supervision, restart, clear error state |
| Stale validation | Session owns invalidation |
| WebView2 table performance | Pagination and virtualization |
| OneDrive/network file locks | Read-only source access; temp files in app cache |
| Unsigned SmartScreen warnings | Authenticode signing and reputation buildup |
| Scope expansion | Windows-only release 1; defer ARM64/macOS/Linux |

## 10. Definition of done for release 1

- Windows x64 NSIS installer builds successfully.
- Clean-VM installation works without Python, Rust, or Node.js.
- CSV and Excel sources can be opened.
- All eight cleansing operations work.
- Mapping and validation match the established Python behavior.
- Migration checks run from declared template relationships.
- Current-target and migration exports are produced.
- Settings and recent files persist.
- AI configuration and testing work without global environment mutation.
- The AI key is stored outside plaintext settings.
- No known data-corruption or stale-export defects remain.
- User documentation and release notes are complete.

## 11. Immediate next actions

1. Run `npm run sidecar`.
2. Run `npm run tauri build`.
3. Inspect the NSIS package and installed layout.
4. Install on a clean Windows VM.
5. Record cold start, warm load, and package size.
6. Decide one-file versus one-directory sidecar.
7. Record that decision before starting Phase 2.
