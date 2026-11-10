"""0-100 cleanliness score with breakdown.

Counts missing/placeholder cells, inconsistent spellings, and the error-severity
issues produced by ``check``. Notes (values that were changed) never lower the
score; column-level errors are reported separately and do not consume cell budget.
"""
import re

import pandas as pd

from app.core.issues import Issues, Kind, Severity
from app.core.vocab import PLACEHOLDERS, normalized

COUNTRY_GROUPS = {
    "US": {"US", "USA"},
    "GB": {"GB", "GBR", "UK", "UNITEDKINGDOM", "ENGLAND", "GREATBRITAIN"},
    "CA": {"CA", "CAN", "CANADA"},
    "DE": {"DE", "DEU", "GERMANY", "DEUTSCHLAND"},
    "FR": {"FR", "FRA", "FRANCE"},
    "AU": {"AU", "AUS", "AUSTRALIA"},
}
STATUS_GROUPS = {
    "A": {"A", "ACTIVE"},
    "I": {"I", "INACTIVE"},
    "P": {"P", "PENDING"},
    "S": {"S", "SUSPENDED"},
}
PAYMENT_GROUPS = {
    "NET30": {"NET30", "NET 30", "N30", "30DAYS", "30 DAYS"},
    "NET60": {"NET60", "NET 60", "N60"},
    "NET90": {"NET90", "NET 90", "N90"},
    "NET15": {"NET15", "NET 15"},
}
ACCOUNT_GROUPS = {
    "CORP": {"CORP", "CORP.", "CORPORATE", "COMMERCIAL"},
    "SMB": {"SMB"},
    "RETAIL": {"RETAIL"},
    "ENTERPRISE": {"ENTERPRISE"},
}


def cleanliness_score(df: pd.DataFrame, issues: Issues | None = None, label: str = "") -> dict:
    n_rows = len(df)
    total = max(n_rows * len(df.columns), 1)
    missing_cells: set[tuple] = set()
    inc_cells: set[tuple] = set()

    # 1. missing = blank + placeholders
    for c in df.columns:
        s = normalized(df[c])
        idx = df.index[s.isin(PLACEHOLDERS)]
        missing_cells.update((i, c) for i in idx)

    # 2. case-variant inconsistency (Commercial vs COMMERCIAL)
    for c in df.columns:
        s = df[c].astype(str).str.strip()
        mask = ~normalized(df[c]).isin(PLACEHOLDERS)
        s = s[mask]
        if len(s) == 0:
            continue
        for _, group in s.groupby(s.str.upper()):
            if group.nunique() > 1:
                inc_cells.update((i, c) for i in group.index)

    # 3. alias-group inconsistency (USA vs US, P vs PENDING, NET60 vs NET 60)
    alias_cols = {
        "COUNTRY_CODE": COUNTRY_GROUPS, "COUNTRY": COUNTRY_GROUPS, "CSCD": COUNTRY_GROUPS,
        "STATUS_CODE": STATUS_GROUPS, "STATUS": STATUS_GROUPS, "STAT": STATUS_GROUPS,
        "PAYMENT_TERMS": PAYMENT_GROUPS, "TEPY": PAYMENT_GROUPS,
        "ACCOUNT_TYPE": ACCOUNT_GROUPS,
    }
    for col, groups in alias_cols.items():
        if col not in df.columns:
            continue
        s = normalized(df[col])
        s = s[~s.isin(PLACEHOLDERS)]
        canon = {}
        for key, variants in groups.items():
            for v in variants:
                canon[v] = key
        mapped = s.map(lambda v: canon.get(re.sub(r"[^A-Z0-9]", "", v), v))
        tmp = pd.DataFrame({"raw": s, "canon": mapped})
        for _, group in tmp.groupby("canon"):
            if group["raw"].nunique() > 1:
                inc_cells.update((i, col) for i in group.index)

    # 4. validity: whatever check() flagged, counted once per cell
    error_issues = [it for it in (issues or []) if it.severity is Severity.ERROR]
    error_cells = issues.error_cells() if issues is not None else set()
    schema_errors = sum(1 for it in error_issues if it.row is None)

    bad = min(len(missing_cells | inc_cells | error_cells), total)
    details = {
        "missing": len(missing_cells),
        "inconsistent": len(inc_cells - missing_cells),
        "invalid_email": sum(1 for it in error_issues if it.kind is Kind.BAD_FORMAT and it.field == "EMAIL"),
        "mi_errors": len(error_cells),
        "schema_errors": schema_errors,
    }
    score = round(100 * (1 - bad / total), 1)
    grade = "A" if score >= 95 else "B" if score >= 85 else "C" if score >= 70 else "D" if score >= 50 else "F"
    return {
        "score": score,
        "grade": grade,
        "bad_cells": bad,
        "total_cells": total,
        "rows": n_rows,
        "cols": len(df.columns),
        "details": details,
        "label": label,
    }
