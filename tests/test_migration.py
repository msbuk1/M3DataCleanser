import pandas as pd
import pytest

from app.core.io import SRC_ROW
from app.core.issues import LEGACY_COLUMNS, Kind, Severity
from app.core.migration import MigrationSet
from app.core.targets import TARGETS, Target


def frame(**data):
    n = len(next(iter(data.values())))
    return pd.DataFrame(data, index=pd.Index(range(n), name=SRC_ROW))


def parent_target():
    return Target.from_template(
        "parent.json",
        {"entity": "Parent", "order": 1, "fields": [{"name": "ITNO", "required": True}]},
        {},
    )


def child_target(fields=None, cross=None, order=2):
    return Target.from_template(
        "child.json",
        {
            "entity": "Child",
            "order": order,
            "fields": fields or [{"name": "ITNO"}, {"name": "FACI"}],
            "cross_checks": cross
            if cross is not None
            else [{"parent": "parent.json", "parent_keys": ["ITNO"], "child_keys": ["ITNO"]}],
        },
        {},
    )


def test_add_replaces_a_member_and_survives_a_recheck():
    migration = MigrationSet()
    migration.add(child_target(), frame(ITNO=["Z"]))
    assert len(migration) == 1

    migration.add(child_target(), frame(ITNO=["A"]))

    assert len(migration) == 1
    assert migration.frame("child.json")["ITNO"].tolist() == ["A"]


def test_load_order_comes_from_the_targets_not_the_insertion_order():
    migration = MigrationSet()
    migration.add(child_target(), frame(ITNO=["A"]))
    migration.add(parent_target(), frame(ITNO=["A"]))

    assert migration.load_order() == ["parent.json", "child.json"]


def test_orphans_are_reported_with_target_and_source_row():
    migration = MigrationSet()
    migration.add(parent_target(), frame(ITNO=["A"]))
    migration.add(child_target(), frame(ITNO=["A", "Z"]))

    orphans = [it for it in migration.check() if it.kind is Kind.ORPHAN]

    assert len(orphans) == 1
    orphan = orphans[0]
    assert (orphan.target, orphan.row, orphan.before) == ("child.json", 1, "Z")
    assert (orphan.stage, orphan.severity) == ("cross", Severity.ERROR)
    assert "parent.json" in orphan.message


def test_missing_parent_is_a_warning_not_silence():
    migration = MigrationSet()
    migration.add(child_target(), frame(ITNO=["Z"]))

    issues = migration.check()
    skipped = [it for it in issues if it.kind is Kind.SKIPPED]

    assert len(skipped) == 1
    assert skipped[0].severity is Severity.WARN
    assert "parent.json not in migration set" in skipped[0].message


def test_composite_keys_are_compared_as_a_pair():
    parent = Target.from_template(
        "parent.json",
        {"entity": "Parent", "order": 1, "fields": [{"name": "FACI"}, {"name": "ITNO"}]},
        {},
    )
    child = Target.from_template(
        "child.json",
        {
            "entity": "Child",
            "order": 2,
            "fields": [{"name": "FACI"}, {"name": "ITNO"}, {"name": "WHLO"}],
            "cross_checks": [
                {
                    "parent": "parent.json",
                    "parent_keys": ["FACI", "ITNO"],
                    "child_keys": ["FACI", "ITNO"],
                }
            ],
        },
        {},
    )
    migration = MigrationSet()
    migration.add(parent, frame(FACI=["100"], ITNO=["A"]))
    migration.add(child, frame(FACI=["100", "200"], ITNO=["A", "B"], WHLO=["101", "102"]))

    orphans = [it for it in migration.check() if it.kind is Kind.ORPHAN]

    assert [(it.row, it.before) for it in orphans] == [(1, "200|B")]


def test_a_missing_key_column_skips_with_a_reason():
    parent = Target.from_template(
        "parent.json", {"entity": "Parent", "order": 1, "fields": [{"name": "ITNO"}]}, {}
    )
    child = Target.from_template(
        "child.json",
        {
            "entity": "Child",
            "order": 2,
            "fields": [{"name": "ITNO"}],
            "cross_checks": [
                {
                    "parent": "parent.json",
                    "parent_keys": ["ITNO"],
                    "child_keys": ["PRNO"],
                }
            ],
        },
        {},
    )
    migration = MigrationSet()
    migration.add(parent, frame(ITNO=["A"]))
    migration.add(child, frame(ITNO=["A"]))

    skipped = [it for it in migration.check() if it.kind is Kind.SKIPPED]

    assert len(skipped) == 1
    assert "PRNO" in skipped[0].message


def test_check_includes_per_target_issues():
    child = child_target(fields=[{"name": "ITNO"}, {"name": "DESC", "required": True}])
    migration = MigrationSet()
    migration.add(child, frame(ITNO=["A", "B"], DESC=["ok", ""]))

    kinds = {it.kind for it in migration.check() if it.target == "child.json"}

    assert Kind.MANDATORY_BLANK in kinds


def test_rechecking_after_replace_uses_the_new_frame():
    migration = MigrationSet()
    migration.add(parent_target(), frame(ITNO=["A"]))
    migration.add(child_target(), frame(ITNO=["Z"]))
    assert any(it.kind is Kind.ORPHAN for it in migration.check())

    migration.add(child_target(), frame(ITNO=["A"]))

    assert not any(it.kind is Kind.ORPHAN for it in migration.check())


def test_export_writes_one_csv_per_member_and_a_combined_sheet(tmp_path):
    migration = MigrationSet()
    migration.add(parent_target(), frame(ITNO=["A"]))
    migration.add(child_target(), frame(ITNO=["Z"]))

    written = migration.export(tmp_path)

    names = sorted(p.name for p in written)
    assert names == ["ERRORS_MIGRATION.xlsx", "M3_READY_child.csv", "M3_READY_parent.csv"]

    parent_csv = pd.read_csv(tmp_path / "M3_READY_parent.csv")
    assert list(parent_csv.columns) == ["ITNO"]
    assert SRC_ROW not in parent_csv.columns

    errors = pd.read_excel(tmp_path / "ERRORS_MIGRATION.xlsx")
    assert list(errors.columns) == LEGACY_COLUMNS
    orphan = errors[errors["target"] == "child.json"]
    assert orphan.shape[0] == 1
    assert orphan.iloc[0]["value"] == "Z"


def test_remove_and_clear():
    migration = MigrationSet()
    migration.add(parent_target(), frame(ITNO=["A"]))
    migration.add(child_target(), frame(ITNO=["A"]))

    migration.remove("parent.json")
    assert migration.members() == ["child.json"]

    migration.clear()
    assert len(migration) == 0
    assert not migration


def test_real_templates_declare_their_relationships():
    facets = TARGETS.get("MMS200_Fac.json").cross_checks
    warehouse = TARGETS.get("MMS200_Whs.json").cross_checks
    structure = TARGETS.get("PDS001_Header.json").cross_checks

    assert facets[0]["parent"] == "MMS200_Basic.json"
    assert warehouse[0]["parent_keys"] == ["FACI", "ITNO"]
    assert structure[0]["child_keys"] == ["PRNO"]
