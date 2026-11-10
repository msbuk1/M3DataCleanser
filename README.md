# M3 Data Cleanser (CloudSuite, desktop)

Legacy CSV/Excel -> M3 MI-ready CSV + ERRORS Excel. Targets MMS200MI, CRS610MI, CRS620MI, PDS001MI.

## Run
```
pip install -r requirements.txt
python -m app.main
```
Flow: Open CSV/Excel -> pick template -> Validate -> Export.

Templates in `templates/` use exact MI field names/lengths. Edit `code_tables.json` per tenant (FACI/WHLO/UNMS/CSCD/CUCD + Whs defaults). Each template declares its own `order`, `defaults_key` and `code_tables`, so defaults are scoped per target: only MMS200 Basic and Whs declare one. CRS/PDS targets get no defaults — a supplier ORTY must come from the source.

- Customer: autonumber CUNO, legacy no -> YREF (+ ALCU first 10)
- Load order: MMS200 Basic -> Fac -> Whs, then CRS610/620, then PDS001
- Orphan check: `app/core/validate.py:find_orphans`

## Dev
```
pip install -r requirements-dev.txt
python -m pytest
```

`app/core/issues.py` is the single record shape for validation errors, recipe
changes and orphan checks; see `GLOSSARY.md` for the vocabulary. The ERRORS
sheet is its legacy projection (row, field, issue, value, stage, severity) and
`row` is the source row of the loaded file, so it survives dedupes.

`app/core/targets.py` is the target catalogue: template metadata plus tenant
codes, composed once and cached for the session (`TARGETS.reload()` after
editing templates).

Settings live in `.settings.json` (gitignored, local only).
