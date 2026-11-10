"""M3 MI-aware checks.

``prepare`` applies defaults and derivations and returns a new frame.
``check`` is read-only and returns Issues. Both take one Target from the
catalogue, so a caller never has to know that a target is schema + codes.
"""
from __future__ import annotations

import pandas as pd

from app.core.issues import Issues, Kind
from app.core.targets import Target
from app.core.vocab import EMAIL_RE, PLACEHOLDERS, normalized


def prepare(df: pd.DataFrame, target: Target) -> pd.DataFrame:
    """Apply the target's defaults and derivations. Read-only on the argument."""
    out = df.copy()
    out.columns = [str(c).strip().upper() for c in out.columns]

    for column, value in target.defaults.items():
        name = str(column).upper()
        if name in out.columns:
            out[name] = out[name].mask(out[name] == "", str(value))

    # Customer autonumber: legacy key travels in YREF, first 10 chars mirror to ALCU.
    if target.entity == "Customer":
        if "YREF" in out.columns and "ALCU" in out.columns:
            derived = out["YREF"].astype(str).str[:10]
            out["ALCU"] = out["ALCU"].mask(out["ALCU"] == "", derived)

    return out


def check(df: pd.DataFrame, target: Target) -> Issues:
    """Validate a prepared frame against one target. Returns typed issues."""
    issues = Issues()
    entity = target.entity

    for name, spec in target.fields.items():
        required = spec.get("required", False)
        if name not in df.columns:
            if required:
                issues.add(Kind.MISSING_COLUMN, field=name, target=entity, message="missing required column")
            continue
        column = df[name]

        # mandatory blank (CUNO is exempt: it is autonumbered on load)
        if required and not spec.get("default"):
            if not (entity == "Customer" and name == "CUNO"):
                for i in df.index[column == ""]:
                    issues.add(Kind.MANDATORY_BLANK, field=name, row=i, target=entity, message="mandatory blank")

        length = spec.get("len")
        if length:
            for i in df.index[column.astype(str).str.len() > length]:
                issues.add(
                    Kind.TOO_LONG,
                    field=name,
                    row=i,
                    target=entity,
                    before=str(column.at[i]),
                    message=f"exceeds len {length}",
                )

        if spec.get("rule") == "upper_nospace_unique":
            for i in df.index[column.astype(str).str.contains(r"\s", na=False)]:
                issues.add(
                    Kind.BAD_FORMAT,
                    field=name,
                    row=i,
                    target=entity,
                    before=str(column.at[i]),
                    message="spaces not allowed in M3 key",
                )
            duplicate = column.duplicated(keep=False) & (column != "")
            for i in df.index[duplicate]:
                issues.add(
                    Kind.DUPLICATE_KEY,
                    field=name,
                    row=i,
                    target=entity,
                    before=str(column.at[i]),
                    message="duplicate key",
                )

    for column_name, allowed in target.code_columns:
        if column_name not in df.columns:
            continue
        for i in df.index[~df[column_name].isin(list(allowed) + [""])]:
            issues.add(
                Kind.BAD_CODE,
                field=column_name,
                row=i,
                target=entity,
                before=str(df.at[i, column_name]),
                message=f"not in {column_name}",
            )

    if "EMAIL" in df.columns:
        values = df["EMAIL"].astype(str).str.strip()
        bad = ~normalized(df["EMAIL"]).isin(PLACEHOLDERS) & (values != "") & ~values.str.match(EMAIL_RE)
        for i in df.index[bad]:
            issues.add(
                Kind.BAD_FORMAT,
                field="EMAIL",
                row=i,
                target=entity,
                before=str(values.at[i]),
                message="not a valid email",
            )

    return issues


def find_orphans(
    basic: pd.DataFrame | None,
    fac: pd.DataFrame | None,
    whs: pd.DataFrame | None,
    bom: pd.DataFrame | None,
) -> Issues:
    """Cross-target checks: every child key must have a parent."""
    issues = Issues()

    def upper(series: pd.Series) -> pd.Series:
        return series.astype(str).str.upper().str.strip()

    def orphan(target: str, field: str, row, value, message: str) -> None:
        issues.add(Kind.ORPHAN, field=field, row=row, target=target, stage="cross",
                   before=str(value), message=message)

    if basic is not None and fac is not None and "ITNO" in basic.columns and "ITNO" in fac.columns:
        parents = set(upper(basic["ITNO"]))
        for i, record in fac.iterrows():
            if str(record.get("ITNO", "")).upper().strip() not in parents:
                orphan("ItemFacility", "ITNO", i, record.get("ITNO", ""),
                       f"orphan - no parent in Basic (FACI {record.get('FACI', '')})")

    if fac is not None and whs is not None and "ITNO" in fac.columns and "ITNO" in whs.columns:
        parents = set(upper(fac["FACI"].astype(str) + "|" + fac["ITNO"].astype(str)))
        for i, record in whs.iterrows():
            key = f"{record.get('FACI', '')}|{record.get('ITNO', '')}".upper().strip()
            if key not in parents:
                orphan("ItemWarehouse", "FACI+ITNO", i, key,
                       f"orphan - no parent in Fac (FACI {record.get('FACI', '')}, WHLO {record.get('WHLO', '')})")

    if basic is not None and bom is not None and "ITNO" in basic.columns:
        parents = set(upper(basic["ITNO"]))
        column = "PRNO" if "PRNO" in bom.columns else "PNNO" if "PNNO" in bom.columns else None
        if column:
            for i, record in bom.iterrows():
                if str(record.get(column, "")).upper().strip() not in parents:
                    orphan("ProductStructureHead", column, i, record.get(column, ""),
                           f"orphan - product not in Basic (FACI {record.get('FACI', '')})")

    return issues
