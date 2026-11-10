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
    marker = target.name  # catalogue name, e.g. CRS610.json
    entity = target.entity

    for name, spec in target.fields.items():
        required = spec.get("required", False)
        if name not in df.columns:
            if required:
                issues.add(Kind.MISSING_COLUMN, field=name, target=marker, message="missing required column")
            continue
        column = df[name]

        # mandatory blank (CUNO is exempt: it is autonumbered on load)
        if required and not spec.get("default"):
            if not (entity == "Customer" and name == "CUNO"):
                for i in df.index[column == ""]:
                    issues.add(Kind.MANDATORY_BLANK, field=name, row=i, target=marker, message="mandatory blank")

        length = spec.get("len")
        if length:
            for i in df.index[column.astype(str).str.len() > length]:
                issues.add(
                    Kind.TOO_LONG,
                    field=name,
                    row=i,
                    target=marker,
                    before=str(column.at[i]),
                    message=f"exceeds len {length}",
                )

        if spec.get("rule") == "upper_nospace_unique":
            for i in df.index[column.astype(str).str.contains(r"\s", na=False)]:
                issues.add(
                    Kind.BAD_FORMAT,
                    field=name,
                    row=i,
                    target=marker,
                    before=str(column.at[i]),
                    message="spaces not allowed in M3 key",
                )
            duplicate = column.duplicated(keep=False) & (column != "")
            for i in df.index[duplicate]:
                issues.add(
                    Kind.DUPLICATE_KEY,
                    field=name,
                    row=i,
                    target=marker,
                    before=str(column.at[i]),
                    message="duplicate key",
                )

    for column_name, allowed in target.code_columns:
        if column_name not in df.columns:
            continue
        allowed_set = set(allowed)
        for i in df.index[~df[column_name].isin(list(allowed) + [""])]:
            value = str(df.at[i, column_name])
            message = f"not in {column_name}"
            domain = target.codes.domain_for(column_name)
            if domain:
                meaning = target.codes.canonical(domain, value).strip()
                if meaning and meaning != value.strip():
                    if meaning in allowed_set:
                        message += f" ({value.strip()} means {meaning})"
                    else:
                        message += f" ({value.strip()} means {meaning}; {meaning} not in code_tables)"
            issues.add(
                Kind.BAD_CODE,
                field=column_name,
                row=i,
                target=marker,
                before=value,
                message=message,
            )

    if "EMAIL" in df.columns:
        values = df["EMAIL"].astype(str).str.strip()
        bad = ~normalized(df["EMAIL"]).isin(PLACEHOLDERS) & (values != "") & ~values.str.match(EMAIL_RE)
        for i in df.index[bad]:
            issues.add(
                Kind.BAD_FORMAT,
                field="EMAIL",
                row=i,
                target=marker,
                before=str(values.at[i]),
                message="not a valid email",
            )

    return issues

