import json
from pathlib import Path

import pandas as pd

from app.core.codes import Codes
from app.core.transforms import apply_recipe
from python_adapter.recipes import run_plan

FIXTURES = Path(__file__).resolve().parent / "fixtures"
CODE_TABLES = Path(__file__).resolve().parents[1] / "templates" / "code_tables.json"


def table_mappings(domain: str) -> list[dict]:
    aliases = json.loads(CODE_TABLES.read_text(encoding="utf-8"))["aliases"]
    mappings = []
    for canonical, variants in aliases.get(domain, {}).items():
        mappings.append({"from": canonical, "to": canonical})
        for variant in variants:
            mappings.append({"from": variant, "to": canonical})
    return mappings


def tables() -> list[dict]:
    return [
        {
            "id": f"curated.{domain}",
            "domain": domain,
            "mappings": table_mappings(domain),
        }
        for domain in ("country", "currency", "uom", "status", "payment")
    ]


def source_frame() -> pd.DataFrame:
    return pd.DataFrame(
        {
            "ITNO": [" a ", "B", "A", "A"],
            "DESC": ["  Acme  Ltd ", "ACME LTD", "Acme, Ltd.", "Acme Ltd"],
            "AMT": ["1,234.50", "(20)", "$5", "bad"],
            "DATE": ["2024-01-02", "01/03/2024", "45293", "not a date"],
            "COUNTRY": ["USA", "Sweden", "FRANCE", "Atlantis"],
            "BLANK": ["", "x", "  ", "y"],
        },
        index=pd.Index([10, 11, 12, 13], name="src_row"),
    )


def legacy_plan():
    return [
        {"op": "trim", "column": "DESC", "params": {"mode": "both", "collapse_inner": True}},
        {"op": "change_case", "column": "DESC", "params": {"case": "title"}},
        {"op": "find_replace", "column": "DESC", "params": {"find": ".", "replace": ""}},
        {"op": "normalize_number", "column": "AMT", "params": {"output_type": "decimal"}},
        {"op": "normalize_date", "column": "DATE", "params": {"dayfirst": False}},
        {
            "op": "map_codes",
            "column": "COUNTRY",
            "params": {"domain": "country"},
        },
        {"op": "fill_defaults", "column": "BLANK", "params": {"fill_value": "UNKNOWN"}},
        {
            "op": "drop_duplicates",
            "params": {"subset": ["ITNO"], "keep": "first"},
        },
    ]


def adapter_plan():
    return {
        "version": 1,
        "steps": [
            {
                "id": "s01",
                "op": "trim",
                "label": "Trim description",
                "column": "DESC",
                "params": {"mode": "both", "collapse_inner": True},
                "enabled": True,
            },
            {
                "id": "s02",
                "op": "change_case",
                "label": "Title description",
                "column": "DESC",
                "params": {"case": "title"},
                "enabled": True,
            },
            {
                "id": "s03",
                "op": "find_replace",
                "label": "Remove dots",
                "column": "DESC",
                "params": {"find": ".", "replace": ""},
                "enabled": True,
            },
            {
                "id": "s04",
                "op": "normalize_number",
                "label": "Normalize amount",
                "column": "AMT",
                "params": {"output_type": "decimal"},
                "enabled": True,
            },
            {
                "id": "s05",
                "op": "normalize_date",
                "label": "Normalize date",
                "column": "DATE",
                "params": {"dayfirst": False},
                "enabled": True,
            },
            {
                "id": "s06",
                "op": "map_codes",
                "label": "Map country",
                "column": "COUNTRY",
                "params": {"table_id": "curated.country", "domain": "country"},
                "enabled": True,
            },
            {
                "id": "s07",
                "op": "fill_defaults",
                "label": "Fill blanks",
                "column": "BLANK",
                "params": {"fill_value": "UNKNOWN"},
                "enabled": True,
            },
            {
                "id": "s08",
                "op": "drop_duplicates",
                "label": "Drop duplicate items",
                "column": "ITNO",
                "params": {"subset": ["ITNO"], "keep": "first"},
                "enabled": True,
            },
        ],
    }


def test_legacy_recipe_parity_for_all_eight_operations():
    legacy_frame = source_frame()
    legacy_out, legacy_issues = apply_recipe(
        legacy_frame,
        legacy_plan(),
        codes=Codes.from_tables(json.loads(CODE_TABLES.read_text(encoding="utf-8"))),
    )

    adapter_frame = source_frame().reset_index()
    result = run_plan(adapter_frame, adapter_plan(), tables=tables())
    adapter_out = result["frame"]

    assert adapter_out.columns.tolist() == ["src_row", *legacy_out.columns.tolist()]
    assert adapter_out["src_row"].tolist() == legacy_out.index.tolist()
    for column in legacy_out.columns:
        assert adapter_out[column].tolist() == legacy_out[column].tolist(), column

    legacy_tuples = [
        (issue.kind.value, issue.row, issue.field, issue.before, issue.after, issue.message)
        for issue in legacy_issues
    ]
    adapter_tuples = [
        (issue["kind"], issue["row"], issue["field"], issue["before"], issue["after"], issue["message"])
        for issue in result["issues"]
    ]
    assert adapter_tuples == legacy_tuples


def test_new_actions_and_unmapped_policy_are_deterministic():
    table = {
        "id": "custom.codes",
        "domain": "custom",
        "mappings": [
            {"from": "ALPHA", "to": "A"},
            {"from": "BETA", "to": "B"},
        ],
    }
    frame = pd.DataFrame(
        {
            "src_row": [0, 1, 2, 3],
            "CODE": ["alpha", "BETA", "unknown", ""],
            "PHONE": ["+1 (555) 010-2000", "555.010.2001", "", "abc"],
            "LONG": ["  abcdef  ", "x", "", "  "],
            "FILL": ["", "value", "  ", "x"],
        }
    )
    plan = {
        "version": 1,
        "steps": [
            {
                "id": "s1",
                "op": "lookup",
                "column": "CODE",
                "params": {"table_id": "custom.codes", "unmapped": "keep"},
                "enabled": True,
            },
            {
                "id": "s2",
                "op": "pattern",
                "column": "PHONE",
                "params": {"format": "digits"},
                "enabled": True,
            },
            {
                "id": "s3",
                "op": "truncate",
                "column": "LONG",
                "params": {"length": 3},
                "enabled": True,
            },
            {
                "id": "s4",
                "op": "fill",
                "column": "FILL",
                "params": {"value": "UNKNOWN"},
                "enabled": True,
            },
        ],
    }

    result = run_plan(frame, plan, tables=[table])

    assert result["frame"]["CODE"].tolist() == ["A", "B", "unknown", ""]
    assert result["frame"]["PHONE"].tolist() == ["15550102000", "5550102001", "", ""]
    assert result["frame"]["LONG"].tolist() == ["  a", "x", "", "  "]
    assert result["frame"]["FILL"].tolist() == ["UNKNOWN", "value", "UNKNOWN", "x"]
    assert result["steps"][0]["unmapped_count"] == 1
    assert result["steps"][0]["unmapped_values"] == ["unknown"]
    assert result["blocking"] is False

    payment = {
        "id": "curated.payment",
        "domain": "payment",
        "target_length": 3,
        "mappings": [{"from": "NET 30", "to": "NET30"}, {"from": "NET30", "to": "NET30"}],
    }
    payment_result = run_plan(
        pd.DataFrame({"src_row": [0], "PAY_TERM": ["NET 30"]}),
        {
            "version": 1,
            "steps": [
                {
                    "id": "p1",
                    "op": "lookup",
                    "column": "PAY_TERM",
                    "params": {"table_id": "curated.payment", "unmapped": "keep"},
                    "enabled": True,
                }
            ],
        },
        tables=[payment],
    )
    assert payment_result["blocking"] is True
    assert payment_result["steps"][0]["over_length_values"] == ["NET30"]


def test_trace_captures_raw_and_each_applied_step_and_survives_dedupe():
    frame = pd.DataFrame(
        {
            "src_row": [10, 11, 12],
            "ITNO": [" a ", "a", "B"],
            "CODE": ["USA", "USA", "Sweden"],
        }
    )
    plan = {
        "version": 1,
        "steps": [
            {
                "id": "s1",
                "op": "trim",
                "label": "Trim item",
                "column": "ITNO",
                "params": {"mode": "both"},
                "enabled": True,
            },
            {
                "id": "s2",
                "op": "lookup",
                "label": "Map country",
                "column": "CODE",
                "params": {"table_id": "curated.country"},
                "enabled": True,
            },
            {
                "id": "s3",
                "op": "drop_duplicates",
                "label": "Drop duplicate items",
                "column": "ITNO",
                "params": {"subset": ["ITNO"], "keep": "first"},
                "enabled": True,
            },
        ],
    }

    result = run_plan(frame, plan, tables=tables(), trace_column="ITNO")
    trace = result["trace"]

    assert [stage["label"] for stage in result["trace_stages"]] == [
        "Raw",
        "Trim item",
        "Drop duplicate items",
    ]
    assert trace["src_row"].tolist() == [10, 11, 12]
    assert trace["stage_0"].tolist() == [" a ", "a", "B"]
    assert trace["stage_1"].tolist() == ["a", "a", "B"]
    assert trace["stage_2"].tolist() == ["a", "", "B"]
    assert trace["stage_2"].tolist() == [
        result["frame"].set_index("src_row").loc[10, "ITNO"],
        "",
        result["frame"].set_index("src_row").loc[12, "ITNO"],
    ]
    assert [stage["changed"] for stage in result["trace_stages"]] == [0, 1, 0]
    assert [stage["removed"] for stage in result["trace_stages"]] == [0, 0, 1]

    code_result = run_plan(frame, plan, tables=tables(), trace_column="CODE")
    code_trace = code_result["trace"]
    assert [stage["label"] for stage in code_result["trace_stages"]] == [
        "Raw",
        "Map country",
        "Drop duplicate items",
    ]
    assert code_trace["stage_0"].tolist() == ["USA", "USA", "Sweden"]
    assert code_trace["stage_1"].tolist() == ["US", "US", "SE"]
    assert code_trace["stage_2"].tolist() == ["US", "", "SE"]


def test_parquet_loaded_frame_keeps_raw_before_values_in_issues(tmp_path):
    source = pd.DataFrame({"src_row": [0], "ITNO": ["  A001  "]})
    path = tmp_path / "source.parquet"
    source.to_parquet(path, index=False)
    loaded = pd.read_parquet(path)

    result = run_plan(
        loaded,
        {
            "version": 1,
            "steps": [
                {
                    "id": "s1",
                    "op": "trim",
                    "column": "ITNO",
                    "params": {"mode": "both"},
                    "enabled": True,
                }
            ],
        },
    )

    assert result["frame"]["ITNO"].tolist() == ["A001"]
    assert result["issues"][0]["before"] == "  A001  "
    assert result["issues"][0]["after"] == "A001"


def test_disabled_steps_have_the_same_summary_shape():
    frame = pd.DataFrame({"src_row": [0], "ITNO": ["A"]})
    result = run_plan(
        frame,
        {
            "version": 1,
            "steps": [
                {
                    "id": "s1",
                    "op": "trim",
                    "column": "ITNO",
                    "params": {"mode": "both"},
                    "enabled": False,
                }
            ],
        },
    )

    assert result["frame"]["ITNO"].tolist() == ["A"]
    assert result["blocking"] is False
    assert result["steps"][0]["status"] == "disabled"
    assert result["steps"][0]["over_length_values"] == []


def test_bad_steps_are_skipped_instead_of_raising():
    frame = pd.DataFrame({"src_row": [0, 1], "ITNO": ["A", "B"]})
    plan = {
        "version": 1,
        "steps": [
            {"id": "s1", "op": "no_such_op", "column": "ITNO", "enabled": True},
            {"id": "s2", "op": "trim", "column": "MISSING", "enabled": True},
            {"id": "s3", "op": "trim", "column": None, "enabled": True},
            {"id": "s4", "op": "truncate", "column": "ITNO", "params": {"length": "x"}, "enabled": True},
        ],
    }

    result = run_plan(frame, plan)

    assert result["frame"]["ITNO"].tolist() == ["A", "B"]
    assert result["skipped"] == 4
    assert all(step["status"] == "skipped" for step in result["steps"])

def test_collapse_spaces_without_edge_trim_and_remove_all_spaces():
    frame = pd.DataFrame(
        {
            "src_row": [0],
            "DESC": ["  Acme   Ltd  "],
            "CODE": ["A B\tC"],
        }
    )
    plan = {
        "version": 1,
        "steps": [
            {
                "id": "s1",
                "op": "trim",
                "label": "Collapse spaces",
                "column": "DESC",
                "params": {"mode": "none", "collapse_inner": True},
                "enabled": True,
            },
            {
                "id": "s2",
                "op": "find_replace",
                "label": "Remove all spaces",
                "column": "CODE",
                "params": {
                    "find": r"\s+",
                    "replace": "",
                    "regex": True,
                    "whole_cell": False,
                    "case_sensitive": True,
                },
                "enabled": True,
            },
        ],
    }

    result = run_plan(frame, plan)

    assert result["frame"].loc[0, "DESC"] == " Acme Ltd "
    assert result["frame"].loc[0, "CODE"] == "ABC"
