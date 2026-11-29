from pathlib import Path

import pandas as pd

from python_adapter.export import export_validation


def test_export_writes_ready_csv_errors_and_audit(tmp_path: Path):
    clean = tmp_path / "clean.parquet"
    issues = tmp_path / "issues.parquet"
    recipe = tmp_path / "recipe.parquet"
    ready = tmp_path / "M3_READY_source.csv"
    errors = tmp_path / "ERRORS_source.xlsx"

    pd.DataFrame(
        {
            "src_row": [0, 1],
            "ITNO": ["001", "002"],
            "ITDS": ["Widget", ""],
        }
    ).to_parquet(clean, index=False)
    pd.DataFrame(
        {
            "kind": ["mandatory_blank"],
            "severity": ["error"],
            "stage": ["check"],
            "row": [1],
            "field": ["ITDS"],
            "before": [None],
            "after": [None],
            "message": ["mandatory blank"],
            "target": ["MMS200_Basic"],
        }
    ).to_parquet(issues, index=False)
    pd.DataFrame(
        {
            "step_id": ["s1"],
            "kind": ["changed"],
            "severity": ["note"],
            "stage": ["recipe"],
            "row": [0],
            "field": ["ITNO"],
            "before": [" 001 "],
            "after": ["001"],
            "message": ["trim"],
        }
    ).to_parquet(recipe, index=False)

    result = export_validation(
        {
            "clean_path": str(clean),
            "issues_path": str(issues),
            "recipe_issues_path": str(recipe),
            "ready_path": str(ready),
            "errors_path": str(errors),
            "metadata": {
                "target_id": "MMS200_Basic",
                "source_sha256": "abc",
                "plan_version": 2,
                "mapping_version": 3,
                "company": "001",
                "division": "001",
                "metadata_source": "template",
            },
        }
    )

    assert result["ready_rows"] == 2
    assert result["error_rows"] == 1
    assert result["audit_rows"] == 2
    assert ready.is_file() and errors.is_file()

    ready_frame = pd.read_csv(ready, dtype=str, keep_default_na=False)
    assert ready_frame.columns.tolist() == ["ITNO", "ITDS"]
    assert ready_frame["ITNO"].tolist() == ["001", "002"]

    errors_frame = pd.read_excel(errors, sheet_name="ERRORS", dtype=str, keep_default_na=False)
    assert errors_frame.columns.tolist() == [
        "row",
        "field",
        "issue",
        "value",
        "stage",
        "severity",
        "target",
    ]
    assert errors_frame.iloc[0]["row"] == "1"
    assert errors_frame.iloc[0]["issue"] == "mandatory blank"

    audit = pd.read_excel(errors, sheet_name="Audit", dtype=str, keep_default_na=False)
    assert "step_id" in audit.columns
    assert "source_sha256" in audit.columns
    assert set(audit["stage"]) == {"check", "recipe"}
    assert set(audit["source_sha256"]) == {"abc"}

    import openpyxl

    workbook = openpyxl.load_workbook(errors, data_only=True)
    sheet = workbook["Audit"]
    headers = [cell.value for cell in sheet[1]]
    recipe_row = next(
        row for row in sheet.iter_rows(min_row=2, values_only=True)
        if row[headers.index("stage")] == "recipe"
    )
    assert recipe_row[headers.index("before")] == " 001 "
    assert recipe_row[headers.index("after")] == "001"
