# Glossary

Domain and architecture terms as this codebase uses them. Add a term when it
starts carrying decisions.

- **Issue** — one finding from any stage: a defect, a skipped step, or a change
  that was made. Recorded as a frozen `Issue` with `kind`, `severity`, `stage`,
  `row`, `field`, `before`, `after`, `message`, `target`.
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
