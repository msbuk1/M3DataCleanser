"""0-100 cleanliness score with breakdown. Counts placeholders + inconsistency, not just blanks."""
import re
import pandas as pd

PLACEHOLDERS = {"", "UNKNOWN", "N/A", "NA", "-", "?", "NONE", "NULL", "NAN", "NAN.", "TBD", "TODO"}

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

EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")


def _upper(s: pd.Series) -> pd.Series:
    return s.astype(str).str.strip().str.upper()


def cleanliness_score(df: pd.DataFrame, errors=None, label: str = "") -> dict:
    n_rows = len(df)
    total = max(n_rows * len(df.columns), 1)
    missing_cells: set[tuple] = set()
    inc_cells: set[tuple] = set()
    invalid_cells: set[tuple] = set()

    # 1. missing = blank + placeholders
    for c in df.columns:
        s = _upper(df[c])
        idx = df.index[s.isin(PLACEHOLDERS)]
        missing_cells.update((i, c) for i in idx)

    # 2. case-variant inconsistency (Commercial vs COMMERCIAL)
    for c in df.columns:
        s = df[c].astype(str).str.strip()
        mask = ~_upper(df[c]).isin(PLACEHOLDERS)
        s = s[mask]
        if len(s) == 0:
            continue
        for _, g in s.groupby(s.str.upper()):
            if g.nunique() > 1:
                inc_cells.update((i, c) for i in g.index)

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
        s = _upper(df[col])
        s = s[~s.isin(PLACEHOLDERS)]
        canon = {}
        for k, variants in groups.items():
            for v in variants:
                canon[v] = k
        mapped = s.map(lambda v: canon.get(re.sub(r"[^A-Z0-9]", "", v), v))
        tmp = pd.DataFrame({"raw": s, "canon": mapped})
        for _, g in tmp.groupby("canon"):
            if g["raw"].nunique() > 1:
                inc_cells.update((i, col) for i in g.index)

    # 4. validity: bad email shape
    if "EMAIL" in df.columns:
        em = df["EMAIL"].astype(str).str.strip()
        mask = ~_upper(df["EMAIL"]).isin(PLACEHOLDERS) & (em != "")
        bad_em = df.index[mask & ~em.str.match(EMAIL_RE)]
        invalid_cells.update((i, "EMAIL") for i in bad_em)

    n_err = len(errors) if errors is not None and not isinstance(errors, pd.DataFrame) else (len(errors) if errors is not None else 0)
    all_bad = missing_cells | inc_cells | invalid_cells
    bad = min(len(all_bad) + n_err, total)
    details = {"missing": len(missing_cells), "inconsistent": len(inc_cells - missing_cells),
               "invalid_email": len(invalid_cells - missing_cells), "mi_errors": n_err}
    score = round(100 * (1 - bad / total), 1)
    grade = "A" if score >= 95 else "B" if score >= 85 else "C" if score >= 70 else "D" if score >= 50 else "F"
    return {"score": score, "grade": grade, "bad_cells": bad, "total_cells": total,
            "rows": n_rows, "cols": len(df.columns), "details": details, "label": label}
