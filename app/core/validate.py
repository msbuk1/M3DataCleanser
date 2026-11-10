"""M3 MI-aware validation against JSON templates + code_tables.json."""
import json
import pathlib
import pandas as pd

TPL_DIR = pathlib.Path(__file__).resolve().parents[2] / "templates"


def load_template(name: str) -> dict:
    return json.loads((TPL_DIR / name).read_text(encoding="utf-8"))


def load_codes() -> dict:
    return json.loads((TPL_DIR / "code_tables.json").read_text(encoding="utf-8"))


def validate_df(df: pd.DataFrame, tpl: dict, codes: dict):
    df = df.copy()
    df.columns = [c.strip().upper() for c in df.columns]
    errors: list[tuple] = []

    # defaults first so mandatory-blank doesn't false-positive
    for src in ("defaults_MMS200_Basic", "defaults_MMS200_Whs"):
        for k, v in codes.get(src, {}).items():
            ku = k.upper()
            if ku in df.columns:
                df[ku] = df[ku].mask(df[ku] == "", str(v))

    for f in tpl.get("fields", []):
        n = f["name"].upper()
        req = f.get("required", False)
        if req and n not in df.columns:
            errors.append((-1, n, "missing required column", ""))
            continue
        if n not in df.columns:
            continue
        # mandatory blank (allow CUNO blank for autonumber)
        if req and not f.get("default"):
            if not (tpl.get("entity") == "Customer" and n == "CUNO"):
                for i in df[df[n] == ""].index:
                    errors.append((int(i), n, "mandatory blank", ""))
        # length
        flen = f.get("len")
        if flen:
            bad = df[n].astype(str).str.len() > flen
            for i in df[bad].index:
                errors.append((int(i), n, f"exceeds len {flen}", df.at[i, n]))
        # rules
        rule = f.get("rule", "")
        if rule == "upper_nospace_unique" and n in df.columns:
            bad = df[n].str.contains(r"\s", na=False)
            for i in df[bad].index:
                errors.append((int(i), n, "spaces not allowed in M3 key", df.at[i, n]))
            dup = df[df.duplicated(n, keep=False) & (df[n] != "")]
            for i in dup.index:
                errors.append((int(i), n, "duplicate key", df.at[i, n]))

    # code tables
    for col, table in [("FACI", "FACI"), ("WHLO", "WHLO"), ("UNMS", "UNMS"), ("CSCD", "CSCD"), ("CUCD", "CUCD")]:
        if col in df.columns and table in codes:
            allowed = set(codes[table])
            bad = ~df[col].isin(list(allowed) + [""])
            for i in df[bad].index:
                errors.append((int(i), col, f"not in {table}", df.at[i, col]))

    # legacy CUNO -> YREF/ALCU for Customer autonumber
    if tpl.get("entity") == "Customer" and "YREF" in df.columns:
        if "ALCU" in df.columns:
            df["ALCU"] = df["ALCU"].mask(df["ALCU"] == "", df["YREF"].str[:10])

    return df, errors


def find_orphans(basic: pd.DataFrame | None, fac: pd.DataFrame | None,
                 whs: pd.DataFrame | None, bom: pd.DataFrame | None):
    errors = []
    def norm(s): return s.astype(str).str.upper().str.strip()
    if basic is not None and fac is not None and "ITNO" in basic.columns and "ITNO" in fac.columns:
        bkeys = set(norm(basic["ITNO"]))
        for i, r in fac.iterrows():
            if str(r.get("ITNO", "")).upper().strip() not in bkeys:
                errors.append((f"FAC:{r.get('FACI','')}/{r.get('ITNO','')}", "ITNO", "orphan - no parent in Basic", r.get("ITNO", "")))
    if fac is not None and whs is not None and "ITNO" in fac.columns and "ITNO" in whs.columns:
        fkeys = set((fac["FACI"].astype(str) + "|" + fac["ITNO"].astype(str)).str.upper())
        for i, r in whs.iterrows():
            k = f"{r.get('FACI','')}|{r.get('ITNO','')}".upper().strip()
            if k not in fkeys:
                errors.append((f"WHS:{r.get('FACI','')}/{r.get('WHLO','')}/{r.get('ITNO','')}", "FACI+ITNO", "orphan - no parent in Fac", k))
    if basic is not None and bom is not None and "ITNO" in basic.columns:
        bkeys = set(norm(basic["ITNO"]))
        col = "PRNO" if "PRNO" in bom.columns else "PNNO" if "PNNO" in bom.columns else None
        if col:
            for i, r in bom.iterrows():
                if str(r.get(col, "")).upper().strip() not in bkeys:
                    errors.append((f"BOM:{r.get('FACI','')}/{r.get(col,'')}", col, "orphan - product not in Basic", r.get(col, "")))
    return errors
