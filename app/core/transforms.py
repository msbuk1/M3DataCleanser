"""Reusable cleansing transforms. Each returns (df, Issues).

The frame's index carries ``src_row``, so every issue points at the row the user
loaded, even after a dedupe. Ops never reset the index.
"""
import re

import pandas as pd

from app.core.issues import Issues, Kind

COUNTRY_ALIASES = {
    "USA": "US", "U.S.": "US", "UNITEDSTATES": "US", "US": "US",
    "UK": "GB", "GREATBRITAIN": "GB", "GB": "GB", "ENGLAND": "GB",
    "DEUTSCHLAND": "DE", "GERMANY": "DE", "DE": "DE",
    "SVERIGE": "SE", "SWEDEN": "SE", "SE": "SE",
    "FRANCE": "FR", "FR": "FR", "NETHERLANDS": "NL", "HOLLAND": "NL", "NL": "NL",
}
CURRENCY_ALIASES = {
    "$": "USD", "US$": "USD", "USDOLLAR": "USD", "USD": "USD",
    "EUR": "EUR", "EURO": "EUR", "€": "EUR",
    "GBP": "GBP", "£": "GBP", "GBPOUNDS": "GBP",
    "SEK": "SEK", "KR": "SEK",
}
UOM_ALIASES = {
    "EA": "PCS", "EACH": "PCS", "PCS.": "PCS", "PCS": "PCS",
    "ST": "PCS", "STK": "PCS", "KILO": "KG", "KILOS": "KG", "KG": "KG",
    "M": "M", "METER": "M", "L": "L", "LITRE": "L", "LITER": "L",
    "BOX": "BOX",
}


def _changed(col: str, before: pd.Series, after: pd.Series, op: str) -> Issues:
    """One note per changed cell, carrying both values and the source row."""
    issues = Issues()
    for i in before.index[before != after]:
        issues.add(
            Kind.CHANGED,
            field=col,
            row=i,
            stage="recipe",
            before=str(before[i]),
            after=str(after[i]),
            message=op,
        )
    return issues


def op_trim(df, col, mode="both", collapse_inner=False):
    before = df[col].astype(str)
    s = before.copy()
    if mode in ("both", "leading"):
        s = s.str.lstrip()
    if mode in ("both", "trailing"):
        s = s.str.rstrip()
    if collapse_inner:
        s = s.str.replace(r"\s+", " ", regex=True)
    df[col] = s
    return df, _changed(col, before, s, "trim")


def op_change_case(df, col, case="upper"):
    before = df[col].astype(str)
    if case == "upper":
        s = before.str.upper()
    elif case == "lower":
        s = before.str.lower()
    elif case == "title":
        s = before.str.title()
    else:
        s = before.copy()
    df[col] = s
    return df, _changed(col, before, s, "change_case")


def op_find_replace(df, col, find, replace="", regex=False, whole_cell=False, case_sensitive=True):
    if find == "":
        return df, Issues()
    before = df[col].astype(str)
    if whole_cell:
        if regex:
            flags = "" if case_sensitive else "(?i)"
            mask = before.str.fullmatch(flags + find, na=False)
        else:
            mask = before == find if case_sensitive else before.str.upper() == str(find).upper()
        df[col] = before.mask(mask, replace)
    else:
        df[col] = before.str.replace(find, replace, regex=regex, case=case_sensitive)
    return df, _changed(col, before, df[col].astype(str), "find_replace")


def op_normalize_number(df, col, output_type="decimal"):
    def parse(v):
        original = v
        v = str(v).strip().replace(" ", "").replace("'", "")
        if v in ("", "nan", "None", "-", "N/A", "n/a"):
            return "", original
        neg = False
        if v.startswith("(") and v.endswith(")"):
            neg, v = True, v[1:-1]
        v = re.sub(r"[$%]", "", v)
        # last separator is the decimal one
        if "," in v and "." in v:
            if v.rfind(",") > v.rfind("."):
                v = v.replace(".", "").replace(",", ".")
            else:
                v = v.replace(",", "")
        elif "," in v:
            v = v.replace(",", ".")
        try:
            f = float(v)
            if neg:
                f = -f
            if output_type == "int":
                return str(int(round(f))), original
            return (str(int(f)) if f.is_integer() else str(f)), original
        except Exception:
            return v, original

    before = df[col].astype(str)
    df[col] = [parsed[0] for parsed in before.apply(parse)]
    return df, _changed(col, before, df[col].astype(str), "normalize_number")


def op_normalize_date(df, col, dayfirst=False):
    def convert(v):
        v = str(v).strip()
        if v in ("", "nan", "None"):
            return ""
        if re.match(r"^\d{5}$", v):
            try:
                base = pd.Timestamp("1899-12-30")
                return (base + pd.Timedelta(days=int(v))).strftime("%Y%m%d")
            except Exception:
                pass
        try:
            import warnings
            with warnings.catch_warnings():
                warnings.simplefilter("ignore", UserWarning)
                d = pd.to_datetime(v, dayfirst=dayfirst, errors="coerce")
            if pd.isna(d):
                return v
            return d.strftime("%Y%m%d")
        except Exception:
            return v

    before = df[col].astype(str)
    df[col] = before.apply(convert)
    return df, _changed(col, before, df[col].astype(str), "normalize_date")


def op_map_codes(df, col, domain="country"):
    alias = {"country": COUNTRY_ALIASES, "currency": CURRENCY_ALIASES, "uom": UOM_ALIASES}[domain]

    def convert(v):
        original = str(v)
        key = re.sub(r"[^A-Z]", "", original.upper())
        return alias.get(key, alias.get(original.upper(), original))

    before = df[col].astype(str)
    df[col] = [convert(v) for v in before]
    return df, _changed(col, before, df[col].astype(str), "map_codes")


def op_fill_defaults(df, col, fill_value=""):
    before = df[col].astype(str)
    df[col] = df[col].mask(before.str.strip() == "", fill_value)
    return df, _changed(col, before, df[col].astype(str), "fill_defaults")


def op_drop_duplicates(df, col=None, subset=None, keep="first"):
    before = len(df)
    out = df.drop_duplicates(subset=subset, keep=keep)
    issues = Issues()
    issues.add(
        Kind.DEDUPED,
        field=",".join(subset) if subset else "all",
        stage="recipe",
        before=str(before),
        after=str(len(out)),
        message=f"{before - len(out)} duplicate row(s) dropped",
    )
    return out, issues


REGISTRY = {
    "trim": op_trim,
    "change_case": op_change_case,
    "find_replace": op_find_replace,
    "normalize_number": op_normalize_number,
    "normalize_date": op_normalize_date,
    "map_codes": op_map_codes,
    "fill_defaults": op_fill_defaults,
    "drop_duplicates": op_drop_duplicates,
}

# Ops that act on the table rather than one column. Kept as data so callers do
# not have to special-case a name in three places.
TABLE_OPS = {"drop_duplicates"}


def apply_recipe(df: pd.DataFrame, steps: list[dict]) -> tuple[pd.DataFrame, Issues]:
    issues = Issues()
    out = df.copy()
    for step in steps:
        if not step.get("enabled", True):
            continue
        op = step.get("op", "")
        fn = REGISTRY.get(op)
        if fn is None:
            issues.add(Kind.SKIPPED, field=step.get("column") or "", stage="recipe",
                       message=f"unknown op '{op}'")
            continue
        col, params = step.get("column"), dict(step.get("params", {}))
        if op in TABLE_OPS:
            try:
                out, found = fn(out, subset=params.get("subset"), keep=params.get("keep", "first"))
            except TypeError as e:
                issues.add(Kind.SKIPPED, field="", stage="recipe", message=f"bad params: {e}")
                continue
        elif col is None:
            issues.add(Kind.SKIPPED, field="", stage="recipe", message="no column set")
            continue
        elif col not in out.columns:
            issues.add(Kind.SKIPPED, field=col, stage="recipe", message="column missing - skipped")
            continue
        else:
            try:
                out, found = fn(out, col, **params)
            except TypeError as e:
                issues.add(Kind.SKIPPED, field=col, stage="recipe", message=f"bad params: {e}")
                continue
        issues.extend(found)
    return out, issues
