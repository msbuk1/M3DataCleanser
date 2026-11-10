"""Reusable cleansing transforms. Each returns (df, issues). Vectorized pandas."""
import re
import pandas as pd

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


def _issues(rows):
    return pd.DataFrame(rows, columns=["row", "field", "legacy_value", "fixed_value", "mode"])


def op_trim(df, col, mode="both", collapse_inner=False):
    s = df[col].astype(str)
    before = s.copy()
    if mode in ("both", "leading"):
        s = s.str.lstrip()
    if mode in ("both", "trailing"):
        s = s.str.rstrip()
    if collapse_inner:
        s = s.str.replace(r"\s+", " ", regex=True)
    df[col] = s
    changed = before != s
    return df, _issues([(i, col, before[i], s[i], "AUTO") for i in df[changed].index])


def op_change_case(df, col, case="upper"):
    s = df[col].astype(str)
    before = s.copy()
    if case == "upper":
        s = s.str.upper()
    elif case == "lower":
        s = s.str.lower()
    elif case == "title":
        s = s.str.title()
    df[col] = s
    changed = before != s
    return df, _issues([(i, col, before[i], s[i], "AUTO") for i in df[changed].index])


def op_find_replace(df, col, find, replace="", regex=False, whole_cell=False, case_sensitive=True):
    s = df[col].astype(str)
    before = s.copy()
    if find == "":
        return df, _issues([])
    if whole_cell:
        if regex:
            flags = "" if case_sensitive else "(?i)"
            mask = s.str.fullmatch(flags + find, na=False)
        else:
            mask = s == find if case_sensitive else s.str.upper() == str(find).upper()
        df[col] = s.mask(mask, replace)
    else:
        df[col] = s.str.replace(find, replace, regex=regex, case=case_sensitive)
    s = df[col].astype(str)
    changed = before != s
    return df, _issues([(i, col, before[i], s[i], "AUTO") for i in df[changed].index])


def op_normalize_number(df, col, output_type="decimal"):
    def parse(v):
        o = v
        v = str(v).strip().replace(" ", "").replace("'", "")
        if v in ("", "nan", "None", "-", "N/A", "n/a"):
            return "", o
        neg = False
        if v.startswith("(") and v.endswith(")"):
            neg, v = True, v[1:-1]
        v = re.sub(r"[$%]", "", v)
        # last sep is decimal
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
                return str(int(round(f))), o
            return (str(int(f)) if f.is_integer() else str(f)), o
        except Exception:
            return v, o
    before = df[col].astype(str).copy()
    parsed = before.apply(parse)
    df[col] = [p[0] for p in parsed]
    rows = [(i, col, before[i], df.at[i, col], "AUTO") for i in df.index if before[i] != df.at[i, col]]
    return df, _issues(rows)


def op_normalize_date(df, col, dayfirst=False):
    s = df[col].astype(str)
    before = s.copy()
    # Excel serial
    def conv(v):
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
    df[col] = s.apply(conv)
    changed = before != df[col]
    return df, _issues([(i, col, before[i], df.at[i, col], "AUTO") for i in df[changed].index])


def op_map_codes(df, col, domain="country"):
    alias = {"country": COUNTRY_ALIASES, "currency": CURRENCY_ALIASES, "uom": UOM_ALIASES}[domain]
    def conv(v):
        o = str(v)
        k = re.sub(r"[^A-Z]", "", o.upper())
        return alias.get(k, alias.get(o.upper(), o)), o
    before = df[col].astype(str).copy()
    res = before.apply(conv)
    df[col] = [r[0] for r in res]
    rows = [(i, col, before[i], df.at[i, col], "AUTO" if before[i] != df.at[i, col] else "") for i in df.index if before[i] != df.at[i, col]]
    return df, _issues(rows)


def op_fill_defaults(df, col, fill_value=""):
    before = df[col].astype(str).copy()
    df[col] = df[col].mask(df[col].astype(str).str.strip() == "", fill_value)
    changed = before != df[col]
    return df, _issues([(i, col, before[i], df.at[i, col], "AUTO") for i in df[changed].index])


def op_drop_duplicates(df, col=None, subset=None, keep="first"):
    before = len(df)
    # keep the index: it carries src_row, and resetting it silently renumbers rows
    df2 = df.drop_duplicates(subset=subset, keep=keep)
    return df2, _issues([(-1, ",".join(subset) if subset else "all", f"{before} rows", f"{len(df2)} rows", "AUTO")])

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


def apply_recipe(df: pd.DataFrame, steps: list[dict]):
    all_issues = []
    skipped = []
    out = df.copy()
    for st in steps:
        if not st.get("enabled", True):
            continue
        fn = REGISTRY.get(st["op"])
        if not fn:
            skipped.append((st.get("id", "?"), st.get("op"), "unknown op"))
            continue
        col, params = st.get("column"), dict(st.get("params", {}))
        try:
            if st["op"] == "drop_duplicates":
                out, iss = fn(out, subset=params.get("subset"), keep=params.get("keep", "first"))
            elif col is None:
                continue
            elif col not in out.columns:
                skipped.append((st.get("id", "?"), col, "column missing — skipped"))
                continue
            else:
                out, iss = fn(out, col, **params)
        except TypeError as e:
            skipped.append((st.get("id", "?"), col, f"bad params: {e}"))
            continue
        all_issues.append(iss)
    if skipped:
        skip_df = pd.DataFrame(skipped, columns=["row", "field", "legacy_value", "fixed_value", "mode"])
        # normalize to issues schema
        skip_df = pd.DataFrame([{"row": r, "field": f, "legacy_value": m, "fixed_value": "", "mode": "SKIPPED"} for r, f, m in skipped])
        all_issues.append(skip_df)
    if all_issues:
        return out, pd.concat(all_issues, ignore_index=True)
    return out, pd.DataFrame(columns=["row", "field", "legacy_value", "fixed_value", "mode"])
