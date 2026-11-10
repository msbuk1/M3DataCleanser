"""The vocabulary of "nothing useful", shared by profiling, scoring and checks.

Code domains (country, currency, UoM) will join this module when the tenant
tables get one interface; today it only holds what two modules already agree on.
"""
from __future__ import annotations

import re

import pandas as pd

PLACEHOLDERS = frozenset(
    {"", "UNKNOWN", "N/A", "NA", "-", "?", "NONE", "NULL", "NAN", "NAN.", "TBD", "TODO"}
)

EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")


def normalized(values: pd.Series) -> pd.Series:
    """Upper-cased, trimmed view used for every vocabulary comparison."""
    return values.astype(str).str.strip().str.upper()
