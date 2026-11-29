"""Excel/CSV export for the workbench validation result."""
from __future__ import annotations

from pathlib import Path

import pandas as pd

LEGACY_COLUMNS = ["row", "field", "issue", "value", "stage", "severity", "target"]
AUDIT_COLUMNS = [
    "stage",
    "target",
    "severity",
    "kind",
    "row",
    "field",
    "before",
    "after",
    "message",
    "step_id",
    "source_sha256",
    "plan_version",
    "mapping_version",
    "company",
    "division",
    "metadata_source",
]


def _issues(path: str | None) -> pd.DataFrame:
    if not path or not Path(path).is_file():
        return pd.DataFrame()
    return pd.read_parquet(path)


def _legacy_projection(frame: pd.DataFrame) -> pd.DataFrame:
    if frame.empty:
        return pd.DataFrame(columns=LEGACY_COLUMNS)
    out = pd.DataFrame()
    out["row"] = frame["row"].apply(lambda value: "" if pd.isna(value) else int(value))
    out["field"] = frame["field"].fillna("").astype(str)
    out["issue"] = frame["message"].fillna("").astype(str)
    out["value"] = [
        str(before) if not pd.isna(before) else ("" if pd.isna(after) else str(after))
        for before, after in zip(frame["before"], frame["after"])
    ]
    out["stage"] = frame["stage"].fillna("check").astype(str)
    out["severity"] = frame["severity"].fillna("error").astype(str)
    out["target"] = frame["target"].fillna("").astype(str)
    return out[LEGACY_COLUMNS]


def export_validation(payload: dict) -> dict:
    clean_path = Path(str(payload["clean_path"]))
    issues_path = payload.get("issues_path")
    recipe_path = payload.get("recipe_issues_path")
    ready_path = Path(str(payload["ready_path"]))
    errors_path = Path(str(payload["errors_path"]))
    metadata = payload.get("metadata") or {}

    ready = pd.read_parquet(clean_path)
    if "src_row" in ready.columns:
        ready = ready.drop(columns=["src_row"])
    ready_path.parent.mkdir(parents=True, exist_ok=True)
    ready.to_csv(ready_path, index=False, encoding="utf-8")

    validation = _issues(issues_path)
    recipes = _issues(recipe_path)
    errors = _legacy_projection(validation)

    audit_parts = []
    if not validation.empty:
        part = validation.copy()
        part["step_id"] = ""
        audit_parts.append(part)
    if not recipes.empty:
        part = recipes.copy()
        if "target" not in part.columns:
            part["target"] = str(metadata.get("target_id") or "")
        if "step_id" not in part.columns:
            part["step_id"] = ""
        audit_parts.append(part)
    audit = pd.concat(audit_parts, ignore_index=True) if audit_parts else pd.DataFrame()
    if audit.empty:
        audit = pd.DataFrame(columns=AUDIT_COLUMNS)
    else:
        for column in [
            "before",
            "after",
            "message",
            "kind",
            "row",
            "field",
            "stage",
            "severity",
            "target",
            "step_id",
        ]:
            if column not in audit.columns:
                audit[column] = None
        audit["step_id"] = audit["step_id"].fillna("").astype(str)
        for key in [
            "source_sha256",
            "plan_version",
            "mapping_version",
            "company",
            "division",
            "metadata_source",
        ]:
            audit[key] = metadata.get(key)
        audit = audit[AUDIT_COLUMNS]

    errors_path.parent.mkdir(parents=True, exist_ok=True)
    with pd.ExcelWriter(errors_path, engine="openpyxl") as writer:
        errors.to_excel(writer, sheet_name="ERRORS", index=False)
        audit.to_excel(writer, sheet_name="Audit", index=False)

    return {
        "ready_path": str(ready_path),
        "errors_path": str(errors_path),
        "ready_rows": int(len(ready)),
        "error_rows": int(len(errors)),
        "audit_rows": int(len(audit)),
    }
