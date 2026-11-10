"""Legacy cleanliness profiling — runs before any M3 mapping."""
import pandas as pd

from app.core.vocab import PLACEHOLDERS, normalized


def profile_df(df: pd.DataFrame) -> pd.DataFrame:
    rows = []
    n = len(df)
    for col in df.columns:
        s = df[col].astype(str)
        missing = int(normalized(df[col]).isin(PLACEHOLDERS).sum())
        uniq = int(df[col].nunique(dropna=False))
        sample = " | ".join(df[col][df[col] != ""].head(3).tolist())
        # whitespace issues
        ws = int((s != s.str.strip()).sum())
        # case issues (mixed case in keys)
        rows.append({
            "legacy_column": col,
            "rows": n,
            "missing": missing,
            "missing_%": round(100 * missing / max(n, 1), 1),
            "unique": uniq,
            "dups": n - uniq,
            "whitespace_issues": ws,
            "sample_values": sample[:120],
        })
    return pd.DataFrame(rows)
