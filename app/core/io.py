"""Safe CSV/Excel loader for legacy M3 extracts. Forces text to preserve leading zeros."""
import pandas as pd
import pathlib

# Stable row identity assigned once, at load. Carried as the frame's index so it
# survives every transform, and never written to exports (index=False).
SRC_ROW = "src_row"


def _unique(cols: list[str]) -> list[str]:
    seen: dict[str, int] = {}
    out = []
    for c in cols:
        c = (c or "UNNAMED").strip().upper() or "UNNAMED"
        if c in seen:
            seen[c] += 1
            out.append(f"{c}__{seen[c]}")
        else:
            seen[c] = 0
            out.append(c)
    return out


def load_table(path: str) -> pd.DataFrame:
    p = pathlib.Path(path)
    df = None
    if p.suffix.lower() == ".csv":
        # try common legacy encodings / delimiters
        for enc in ("utf-8-sig", "cp1252", "latin1"):
            for sep in (",", ";", "\t", "|"):
                try:
                    cand = pd.read_csv(p, dtype=str, keep_default_na=False, encoding=enc, sep=sep, engine="python")
                    if len(cand.columns) > 1:
                        df = cand
                        break
                except Exception:
                    continue
            if df is not None:
                break
        if df is None:
            df = pd.read_csv(p, dtype=str, keep_default_na=False, encoding="utf-8-sig")
    else:
        # Excel: read first sheet
        df = pd.read_excel(p, dtype=str, keep_default_na=False)
    df.columns = _unique([str(c) for c in df.columns])
    # drop totally empty rows/cols, trim
    df = df.loc[:, ~(df == "").all(axis=0)]
    df = df.loc[~(df == "").all(axis=1)]
    for c in df.columns:
        df[c] = df[c].astype(str).str.strip()
    df.index = df.index.rename(SRC_ROW)
    return df
