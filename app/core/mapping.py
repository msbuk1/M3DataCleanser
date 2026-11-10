"""Legacy -> M3 column mapping with auto-suggest."""
import json
import re
import pathlib

# common legacy header aliases -> M3 field
ALIASES = {
    "ITEM": "ITNO", "ITEMNO": "ITNO", "ITEM_NUMBER": "ITNO", "PRODUCT": "PRNO",
    "DESC": "ITDS", "DESCRIPTION": "ITDS", "NAME": "ITDS",
    "CUSTOMER": "CUNO", "CUSTNO": "CUNO", "CUSTOMERNO": "CUNO",
    "SUPPLIER": "SUNO", "VENDOR": "SUNO",
    "FACILITY": "FACI", "SITE": "FACI", "WAREHOUSE": "WHLO",
    "UOM": "UNMS", "UNIT": "UNMS", "COUNTRY": "CSCD", "CURRENCY": "CUCD",
}


def norm(s: str) -> str:
    return re.sub(r"[^A-Z0-9]", "", s.upper())


def suggest_mapping(legacy_cols: list[str], m3_fields: list[dict]) -> dict:
    """Return {legacy_col: M3_FIELD or ''}."""
    m3_by_norm = {norm(f["name"]): f["name"] for f in m3_fields}
    out = {}
    for lc in legacy_cols:
        n = norm(lc)
        if n in m3_by_norm:
            out[lc] = m3_by_norm[n]
            continue
        if n in ALIASES and ALIASES[n] in m3_by_norm.values():
            out[lc] = ALIASES[n]
            continue
        # contains match, e.g. ITEM_DESCRIPTION -> ITDS
        hit = ""
        for mn, orig in m3_by_norm.items():
            if mn in n or n in mn:
                hit = orig
                break
        out[lc] = hit
    return out


def apply_mapping(df, mapping: dict):
    """Rename legacy cols to M3 names per mapping, drop unmapped. Returns new df with UPPER cols."""
    ren = {lc: m3.upper() for lc, m3 in mapping.items() if m3}
    out = df.rename(columns={k: v for k, v in ren.items() if k in df.columns})
    # keep only mapped cols
    keep = [c for c in out.columns if c.upper() in ren.values()]
    out = out[keep]
    out.columns = [c.upper() for c in out.columns]
    return out


def save_mapping(path: str, mapping: dict):
    pathlib.Path(path).write_text(json.dumps(mapping, indent=2), encoding="utf-8")


def load_mapping(path: str) -> dict:
    return json.loads(pathlib.Path(path).read_text(encoding="utf-8"))
