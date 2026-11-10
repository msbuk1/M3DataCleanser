import json

import pandas as pd
import pytest

from app.core.issues import Kind
from app.core.session import Session, SessionError
from app.core.targets import TARGETS

CUSTOMER = TARGETS.get("CRS610.json")
MAPPING = {
    "CUSTNO": "CUNO",
    "NAME": "CUNM",
    "STREET": "CUA1",
    "COUNTRY": "CSCD",
    "TYPE": "CUTM",
}


def make_csv(tmp_path, name="legacy.csv", rows=None):
    path = tmp_path / name
    rows = rows or [
        "001,ACME,1 Main,USA,CORP",
        "002,Beta,2 Main,SE,SMB",
    ]
    path.write_text(
        "CUSTNO,NAME,STREET,COUNTRY,TYPE\n" + "\n".join(rows) + "\n",
        encoding="utf-8",
    )
    return path


def loaded(tmp_path, name="legacy.csv"):
    session = Session()
    session.load(make_csv(tmp_path, name), CUSTOMER)
    session.set_mapping(MAPPING)
    return session


def validated(tmp_path, name="legacy.csv"):
    session = loaded(tmp_path, name)
    session.validate()
    return session


def test_load_auto_maps_and_profiles(tmp_path):
    session = Session()
    session.load(make_csv(tmp_path), CUSTOMER)

    assert session.raw is not None
    assert session.mapping["CUSTNO"] == "CUNO"
    assert list(session.profile()["legacy_column"]) == ["CUSTNO", "NAME", "STREET", "COUNTRY", "TYPE"]


def test_end_to_end_load_clean_map_validate_export_migrate(tmp_path):
    session = Session()
    session.load(make_csv(tmp_path), CUSTOMER)
    session.set_mapping(MAPPING)
    session.add_step({"id": "s01", "op": "trim", "column": "NAME", "params": {}})

    session.apply_recipe()
    assert session.cleaned is not None
    assert session.issues is None  # applying a recipe invalidates validation

    issues = session.validate()
    assert session.validated
    assert any(it.kind is Kind.BAD_CODE and it.before == "USA" for it in issues)

    out = tmp_path / "out"
    written = session.export(out)
    assert sorted(p.name for p in written) == [
        "ERRORS_legacy.xlsx",
        "M3_READY_legacy.csv",
        "MAP_legacy.json",
        "RECIPE_legacy.json",
    ]
    errors = pd.read_excel(out / "ERRORS_legacy.xlsx")
    assert "USA means US" in " ".join(errors["issue"].tolist())

    name = session.add_to_migration()
    assert name == "CRS610.json"
    assert "CRS610.json" in session.migration


def test_changing_the_mapping_or_recipe_clears_validation(tmp_path):
    session = validated(tmp_path)
    assert session.validated

    session.set_mapping({**MAPPING, "COUNTRY": "CSCD"})  # identical: no invalidation
    assert session.validated

    session.set_mapping({"CUSTNO": "CUNO"})
    assert not session.validated

    session.validate()
    session.add_step({"op": "trim", "column": "NAME", "params": {}})
    assert not session.validated

    session.validate()
    session.update_step(0, {"params": {"mode": "leading"}})
    assert not session.validated

    session.validate()
    session.remove_step(0)
    assert not session.validated


def test_moving_a_step_reports_its_new_index_and_invalidates(tmp_path):
    session = loaded(tmp_path)
    session.add_step({"op": "trim", "column": "NAME", "params": {}})
    session.add_step({"op": "change_case", "column": "NAME", "params": {"case": "upper"}})
    session.validate()

    assert session.move_step(0, 1) == 1
    assert [step["op"] for step in session.recipe] == ["change_case", "trim"]
    assert not session.validated
    assert session.move_step(0, -1) == 0


def test_undo_removes_the_last_step(tmp_path):
    session = loaded(tmp_path)
    session.add_step({"op": "trim", "column": "NAME", "params": {}})

    session.undo_step()

    assert session.recipe == []


def test_switching_target_invalidates_and_drops_fields_the_target_lacks(tmp_path):
    session = validated(tmp_path)

    session.set_target(TARGETS.get("CRS620.json"))
    assert not session.validated

    session.auto_map()
    assert all(not value or value in session.target.fields for value in session.mapping.values())


def test_export_and_migration_require_validation(tmp_path):
    session = loaded(tmp_path)

    with pytest.raises(SessionError, match="validate"):
        session.export(tmp_path / "out")
    with pytest.raises(SessionError, match="validate"):
        session.add_to_migration()


def test_validate_requires_a_mapping(tmp_path):
    session = Session()
    session.load(make_csv(tmp_path), CUSTOMER)
    session.set_mapping({})

    with pytest.raises(SessionError, match="map at least one column"):
        session.validate()


def test_recipe_round_trips_and_normalises_ids(tmp_path):
    session = loaded(tmp_path)
    session.add_step({"op": "trim", "column": "NAME", "params": {}})
    path = session.save_recipe(tmp_path / "recipe.json")

    session.recipe = []
    session.load_recipe(path)

    assert session.recipe[0]["op"] == "trim"
    assert session.recipe[0]["id"] == "s01"
    assert session.recipe[0]["enabled"] is True
    assert json.loads(path.read_text(encoding="utf-8"))["version"] == 1


def test_mapping_round_trips(tmp_path):
    session = loaded(tmp_path)
    path = session.save_mapping(tmp_path / "map.json")

    session.set_mapping({})
    session.load_mapping(path)

    assert session.mapping["CUSTNO"] == "CUNO"


def test_opening_another_file_keeps_the_migration(tmp_path):
    session = validated(tmp_path, "first.csv")
    session.add_to_migration()

    session.load(make_csv(tmp_path, "second.csv"), CUSTOMER)

    assert "CRS610.json" in session.migration
    assert session.issues is None
    assert session.mapping["CUSTNO"] == "CUNO"
