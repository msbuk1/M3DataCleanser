# M3 Data Cleanser

This repository contains the existing Python desktop application and the Tauri 2 migration prototype.

## Existing Python application

Legacy CSV/Excel → M3 MI-ready CSV + ERRORS Excel. Targets MMS200MI, CRS610MI, CRS620MI, and PDS001MI.

### Run

```powershell
pip install -r requirements.txt
python -m app.main
```

Flow: Open CSV/Excel → pick template → Validate → Export. For a multi-file load, Validate then **Add to migration** for each target, then **Check migration** (per-target checks + parent/child orphans) and **Export migration**.

Templates in `templates/` use exact MI field names/lengths. Edit `code_tables.json` per tenant (FACI/WHLO/UNMS/CSCD/CUCD + Whs defaults). Each template declares its own `order`, `defaults_key`, and `code_tables`, so defaults are scoped per target: only MMS200 Basic and Whs declare one. CRS/PDS targets get no defaults—a supplier ORTY must come from the source.

Code synonyms live in the same file under `aliases` (canonical value → known spellings). Clean-up translates a value to what it means, validation still requires the tenant value, and its message names the meaning (`USA means US`; `FRANCE means FR; FR not in code_tables`).

- Customer: autonumber CUNO, legacy no → YREF (+ ALCU first 10)
- Load order: MMS200 Basic → Fac → Whs, then CRS610/620, then PDS001 (the `order` field in each template)
- Cross-target checks: `app/core/migration.py`; each template declares its `cross_checks` as `{parent, parent_keys, child_keys}`

### Python development checks

```powershell
pip install -r requirements-dev.txt
python -m pytest
```

`app/core/issues.py` is the single record shape for validation errors, recipe changes, and orphan checks; see `GLOSSARY.md` for the vocabulary. The ERRORS sheet is its legacy projection (row, field, issue, value, stage, severity), and `row` is the source row of the loaded file, so it survives dedupes.

`app/core/session.py` owns the four-step flow and migration set; the window just draws its state. `app/core/targets.py` is the target catalogue: template metadata plus tenant codes, composed once and cached for the session (`TARGETS.reload()` after editing templates).

Settings live in `.settings.json` (gitignored, local only). Environment variables of the same names override it for one run; the app never writes them.

---

## Tauri 2 migration prototype

The Tauri prototype implements Option B:

```text
Svelte frontend
  → Tauri command
  → Rust-owned inspection
  → Python pandas adapter
  → canonical Parquet with src_row
  → Rust/Polars validation
  → 100-row preview
```

It proves the cross-language seam and Windows packaging path. It is not yet the full M3 cleansing application. The phased plan is in `BUILD_PLAN.md`; Phase 1 results are in `docs/phase1-results.md`.

### Prerequisites

- Windows 10/11 x64
- Node.js LTS
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio Build Tools with **Desktop development with C++**
- Python 3.11+ with `python_adapter/requirements.txt`

### Run the vertical slice

```powershell
python -m pip install -r python_adapter/requirements.txt
npm install
npm run slice
```

`npm run slice` builds the Python sidecar with PyInstaller, names it for the Rust target triple, and starts Tauri.

Use **Load sample** or open any CSV. The sample intentionally contains a duplicate key, a blank key, and an overlong description so the Rust validation path is visible.

### Verified ION API connection

Development builds include an experimental ION API connection prototype:

```powershell
npm run prototype:connection
```

1. Choose an administrator-provided `.ionapi` Authorized App file.
2. Click **Connect with ION API** and finish SSO.
3. Click **Test ION API connection**.

Rust captures the bearer token in memory and calls `MNS150MI/GetUserData` through the tenant-scoped ION API route. The app remembers only the `.ionapi` path and reuses a dedicated SSO browser profile; the bearer token remains memory-only. **Forget** clears both. The client secret is not stored in app state, logged, or sent to the frontend, and `.ionapi` files are gitignored.

Verified against DEV tenant `ICSGDENA002_DEV`; see `docs/ionapi-connection-results.md`. This prototype is compiled only in development builds.

### MI transaction and table metadata

After connecting with ION API, the development app can load two metadata layers.

- MI transaction metadata comes from `MRS001MI/LstAdtFieldInf` and includes field name, type, length, and description.
- The program catalog uses MDP `les/getPrograms`, retaining only Category `API` and Component `MVX` programs.
- Program and table catalogs are stored persistently per tenant and metadata version, so cached metadata remains available offline.
- Known transactions are listed for supported programs; custom transaction entry covers other valid MI pairs.
- M3 table metadata uses the MDP endpoints `analytics/getMetadataVersion`, `analytics/getTables`, and `analytics/getTableColumns`.
- Only tables with Category `MF` and Component `MVX` are retained.
- The filtered table catalog is cached persistently by tenant and metadata version.
- Table columns are loaded from `les/getColumnsUsedByTable/{table}/MVX`, preserving their natural order, and cached per table.
- Cached tables and previously opened columns work offline; a network connection and ION token are required only for uncached data or an explicit refresh.

MI transaction metadata is the contract for validating mapping lengths, required fields, and unknown target fields. Table metadata provides physical table and column context such as `OCUSMA`.

### What the slice proved

- Python reads CSV and writes canonical Parquet with an explicit `src_row` column.
- Rust/Polars reads that Parquet, validates it, and returns only a 100-row preview.
- The sidecar is a persistent supervised worker: pandas import cost is paid once.
- Measured on the prototype machine: cold PyInstaller one-file startup was about 5.5 seconds; a warm second file load was 0.104 seconds.
- The sample produces 6 rows, 5 columns, and 4 expected issues.

### Tauri checks and packaging

```powershell
npm run check
npm run build
cargo test --manifest-path src-tauri/Cargo.toml
```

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

Release 1 packaging decisions: Windows 10/11 x64, NSIS per-user installation, WebView2 `downloadBootstrapper`, Python sidecar through `externalBin`, and no auto-updater.
