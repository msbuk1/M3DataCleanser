"""The code vocabulary: what a value means, in one place.

The synonym table lives in ``templates/code_tables.json`` under ``aliases``
(canonical value -> known spellings). Clean-up translates meanings, validation
asks whether the tenant allows the stored value, and the score groups by
meaning. All three read this module; only the catalogue reads the file.

Deliberately not here: the tenant's allowed values. Those are per target and
live on ``Target.code_columns``, so validation can respect each template's
declared code tables.
"""
from __future__ import annotations

import re

# Which columns carry which vocabulary. Used by the score and by check messages.
COLUMN_DOMAIN = {
    "CSCD": "country",
    "COUNTRY": "country",
    "COUNTRY_CODE": "country",
    "CUCD": "currency",
    "CURRENCY": "currency",
    "UNMS": "uom",
    "UOM": "uom",
    "STAT": "status",
    "STATUS": "status",
    "STATUS_CODE": "status",
    "TEPY": "payment",
    "PAYMENT_TERMS": "payment",
    "ACCOUNT_TYPE": "account",
}


def _norm(value) -> str:
    return re.sub(r"[^A-Z0-9]", "", str(value).upper())


class Codes:
    """Domain synonyms: canonical value -> known spellings."""

    def __init__(self, aliases: dict | None = None):
        self._lookup: dict[str, dict[str, str]] = {}
        for domain, table in (aliases or {}).items():
            lookup: dict[str, str] = {}
            for canonical, variants in table.items():
                for variant in [canonical, *(variants or [])]:
                    raw = str(variant).strip()
                    for key in {_norm(raw), raw.upper()}:
                        if key:
                            lookup[key] = canonical
            self._lookup[str(domain).lower()] = lookup

    @classmethod
    def from_tables(cls, tables: dict) -> "Codes":
        return cls(aliases=tables.get("aliases", {}))

    def canonical(self, domain: str, value) -> str:
        """What ``value`` means. Unknown values are returned unchanged."""
        raw = str(value)
        lookup = self._lookup.get(str(domain).lower(), {})
        return lookup.get(_norm(raw)) or lookup.get(raw.strip().upper()) or raw

    def domain_for(self, column: str) -> str | None:
        return COLUMN_DOMAIN.get(str(column).upper())


def default_codes() -> Codes:
    """The tenant vocabulary, as loaded by the target catalogue."""
    from app.core.targets import TARGETS

    return TARGETS.codes
