# M3 Data Cleanser (CloudSuite, desktop)

Legacy CSV/Excel -> M3 MI-ready CSV + ERRORS Excel. Targets MMS200MI, CRS610MI, CRS620MI, PDS001MI.

## Run
```
pip install -r requirements.txt
python -m app.main
```
Flow: Open CSV/Excel -> pick template -> Validate -> Export. For a multi-file
load, Validate then **Add to migration** for each target, then **Check
migration** (per-target checks + parent/child orphans) and **Export migration**.

Templates in `templates/` use exact MI field names/lengths. Edit `code_tables.json` per tenant (FACI/WHLO/UNMS/CSCD/CUCD + Whs defaults). Each template declares its own `order`, `defaults_key` and `code_tables`, so defaults are scoped per target: only MMS200 Basic and Whs declare one. CRS/PDS targets get no defaults — a supplier ORTY must come from the source.

Code synonyms live in the same file under `aliases` (canonical value -> known spellings). Clean-up translates a value to what it means, validation still requires the tenant value, and its message names the meaning (`USA means US`; `FRANCE means FR; FR not in code_tables`).

- Customer: autonumber CUNO, legacy no -> YREF (+ ALCU first 10)
- Load order: MMS200 Basic -> Fac -> Whs, then CRS610/620, then PDS001 (the
  `order` field in each template)
- Cross-target checks: `app/core/migration.py`; each template declares its
  `cross_checks` as `{parent, parent_keys, child_keys}`

## Dev
```
pip install -r requirements-dev.txt
python -m pytest
```

`app/core/issues.py` is the single record shape for validation errors, recipe
changes and orphan checks; see `GLOSSARY.md` for the vocabulary. The ERRORS
sheet is its legacy projection (row, field, issue, value, stage, severity) and
`row` is the source row of the loaded file, so it survives dedupes.

`app/core/session.py` owns the four-step flow and the migration set; the window
just draws its state. `app/core/targets.py` is the target catalogue: template
metadata plus tenant codes, composed once and cached for the session
(`TARGETS.reload()` after editing templates).

Settings live in `.settings.json` (gitignored, local only). Environment
variables of the same names override it for one run; the app never writes them.
