import json
import pathlib

import pytest

from app.core.targets import TARGETS, Targets


def write(directory, name, data):
    path = pathlib.Path(directory) / name
    path.write_text(json.dumps(data), encoding="utf-8")
    return path


def catalogue(tmp_path):
    write(tmp_path, "code_tables.json", {
        "FACI": ["100"],
        "CSCD": ["US", "SE"],
        "CONO": "001",
        "defaults_Basic": {"STAT": "20"},
    })
    write(tmp_path, "second.json", {
        "entity": "Second",
        "order": 2,
        "fields": [{"name": "ITNO", "required": True}],
        "code_tables": ["CSCD"],
    })
    write(tmp_path, "first.json", {
        "entity": "First",
        "order": 1,
        "defaults_key": "defaults_Basic",
        "fields": [{"name": "STAT"}, {"name": "faci"}],
        "code_tables": ["FACI", "NOT_IN_CODES"],
        "keys": ["CONO", "ITNO"],
    })
    write(tmp_path, "not_a_target.json", {"hello": "world"})
    return Targets(tmp_path)


def test_list_is_load_order_and_skips_non_targets(tmp_path):
    assert catalogue(tmp_path).list() == ["first.json", "second.json"]


def test_get_composes_fields_defaults_and_code_columns(tmp_path):
    target = catalogue(tmp_path).get("first.json")

    assert target.entity == "First"
    assert list(target.fields) == ["STAT", "FACI"]  # keyed by upper name
    assert target.defaults == {"STAT": "20"}
    assert target.code_columns == (("FACI", ("100",)),)  # undeclared table skipped
    assert target.keys == ("CONO", "ITNO")


def test_required_is_derived_from_the_field_specs(tmp_path):
    assert catalogue(tmp_path).get("second.json").required == ("ITNO",)


def test_unknown_target_lists_the_known_ones(tmp_path):
    with pytest.raises(KeyError, match="first.json"):
        catalogue(tmp_path).get("typo.json")


def test_reload_picks_up_a_new_template(tmp_path):
    targets = catalogue(tmp_path)
    assert len(targets.list()) == 2

    write(tmp_path, "third.json", {"entity": "Third", "order": 0, "fields": [{"name": "ITNO"}]})
    assert len(targets.list()) == 2

    targets.reload()
    assert targets.list()[0] == "third.json"


def test_real_catalogue_is_ordered_and_scoped():
    names = TARGETS.list()
    assert names[0] == "MMS200_Basic.json"
    assert names[-1] == "CRS620_Address.json"
    assert len(names) == 8
    assert names[6:8] == ["CRS610_Address.json", "CRS620_Address.json"]

    assert TARGETS.get("MMS200_Basic.json").defaults["STAT"] == "20"
    assert TARGETS.get("MMS200_Whs.json").defaults["ORTY"] == "P01"


def test_crs_and_pds_targets_get_no_mms_defaults():
    """The leak fix: MMS200 defaults stay in the MMS200 targets."""
    assert TARGETS.get("CRS610.json").defaults == {}
    assert TARGETS.get("CRS620.json").defaults == {}
    assert TARGETS.get("PDS001_Header.json").defaults == {}


def test_crs620_orty_is_required_and_now_unfilled():
    """Documents the deliberate behaviour change: ORTY must come from the source."""
    assert "ORTY" in TARGETS.get("CRS620.json").required


def test_code_columns_come_from_the_template_declaration():
    assert [c for c, _ in TARGETS.get("CRS620.json").code_columns] == ["CSCD", "CUCD"]
    assert [c for c, _ in TARGETS.get("MMS200_Whs.json").code_columns] == ["FACI", "WHLO"]


def test_codes_are_shared_across_targets(tmp_path):
    targets = catalogue(tmp_path)

    assert targets.get("first.json").codes is targets.codes


def test_real_vocabulary_is_the_union_of_the_former_tables():
    codes = TARGETS.codes

    assert codes.canonical("country", "CANADA") == "CA"  # score knew this, transforms did not
    assert codes.canonical("country", "SVERIGE") == "SE"  # transforms knew this, score did not
    assert codes.canonical("uom", "EA") == "PCS"
    assert codes.canonical("status", "ACTIVE") == "A"
    assert codes.canonical("payment", "NET 30") == "NET30"
    assert codes.canonical("account", "CORPORATE") == "CORP"
