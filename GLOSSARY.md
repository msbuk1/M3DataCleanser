# Glossary

Domain and architecture terms as this codebase uses them. Add a term when it
starts carrying decisions.

- **Issue** — one finding from any stage: a defect, a skipped step, or a change
  that was made. Recorded as a frozen `Issue` with `kind`, `severity`, `stage`,
  `row`, `field`, `before`, `after`, `message`, `target` (the catalogue name it
  belongs to, e.g. `CRS610.json`).
- **Kind** — what happened (`missing_column`, `mandatory_blank`, `too_long`,
  `bad_format`, `duplicate_key`, `bad_code`, `orphan`, `skipped`, `changed`,
  `deduped`). One kind per rule, so tests assert on the kind, not on prose.
- **Severity** — how loudly an issue is treated: `error` blocks a clean load,
  `warn` needs review, `note` is audit trail. Assigned per kind in
  `app/core/issues.py`, never inferred by a consumer.
- **Stage** — where in the pipeline an issue arose: `check`, `recipe`, `derive`,
  or `cross` (cross-target orphan checks).
- **Source row** — the stable, 0-based row identity assigned when a file is
  loaded (`src_row`, carried as the frame's index). It survives recipes and
  mapping, and is never written to exports.
- **Issues module** — `app/core/issues.py`: the collector and the only place
  that defines kinds, severities, and the two frame projections
  (full, and legacy for the ERRORS sheet).
- **Target** — one M3 MI target, composed of a template's field specs and the
  tenant code tables that apply to it: `fields`, `required`, `keys`, `defaults`,
  `code_columns`, `cross_checks`, `order`. Loaded by name through the catalogue.
- **Target catalogue** — `app/core/targets.py`: `Targets(directory)` with
  `get(name)`, `list()` (load order) and `reload()`; the app uses the cached
  module-level `TARGETS`. It is the only reader of `templates/`.
- **Cross-check** — a structured entry in a template's `cross_checks`:
  `{parent, parent_keys, child_keys}`. Executed by the migration set, never by a
  hardcoded function.
- **Migration set** — `app/core/migration.py`: the targets loaded together,
  keyed by target name. `check()` re-runs the per-target checks and then every
  cross-check whose parent is present; a missing parent is a `skipped` warn.
  `export(directory)` writes one `M3_READY_<target>.csv` per member and a
  combined `ERRORS_MIGRATION.xlsx`.
- **Codes** — `app/core/codes.py`: the synonym vocabulary (canonical value ->
  known spellings) and the column -> domain map. Loaded from
  `templates/code_tables.json` (`aliases`) through the target catalogue.
  `canonical()` says what a value means; it deliberately does not consult the
  tenant's allowed values, which stay per target in `Target.code_columns`.
- **Domain** — a vocabulary a column belongs to: country, currency, uom, status,
  payment, account. `Codes.domain_for(column)` is the only column -> domain map.
- **Config** — `app/core/settings.py`: the one seam for local settings.
  `Config(path, environ)` reads environment overrides, then the file, then
  defaults; `update()` writes only the file; recent files (newest ten, existing
  only) are owned here. `CONFIG` is the app's instance.
- **Session** — `app/core/session.py`: one owner for the open file's pipeline
  (raw -> cleaned -> mapped -> clean + issues) and the migration set. Every
  change to the data, recipe or mapping clears validation, so a stale validated
  frame cannot be exported. `export()` and `add_to_migration()` require a
  validated frame; the window only draws the state.
