import pandas as pd

from app.core.io import SRC_ROW
from app.core.issues import Kind
from app.core.targets import TARGETS, Target
from app.core.validate import check, find_orphans, prepare

DEFAULT_FIELDS = [
    {"name": "ITNO", "required": True, "len": 3, "rule": "upper_nospace_unique"},
    {"name": "DESC", "required": True, "len": 5},
    {"name": "CSCD", "required": False, "len": 3},
]


def make_target(fields=None, *, entity="Thing", codes=None, code_tables=("CSCD",), defaults_key=None):
    return Target.from_template(
        "thing.json",
        {
            "entity": entity,
            "order": 1,
            "fields": DEFAULT_FIELDS if fields is None else fields,
            "code_tables": list(code_tables),
            "defaults_key": defaults_key,
        },
        {"CSCD": ["US", "SE"]} if codes is None else codes,
    )


TARGET = make_target()


def frame(data):
    n = len(next(iter(data.values())))
    return pd.DataFrame(data, index=pd.Index(range(n), name=SRC_ROW))


def only(issues, kind):
    return [it for it in issues if it.kind is kind]


def test_missing_required_column_is_column_level():
    issues = check(frame({"ITNO": ["A"]}), TARGET)

    missing = only(issues, Kind.MISSING_COLUMN)
    assert [(it.field, it.row) for it in missing] == [("DESC", None)]
    assert missing[0].value == ""


def test_mandatory_blank_points_at_the_source_row():
    issues = check(frame({"ITNO": ["A", "B"], "DESC": ["ok", ""]}), TARGET)

    blanks = only(issues, Kind.MANDATORY_BLANK)
    assert [(it.row, it.field) for it in blanks] == [(1, "DESC")]


def test_too_long_carries_the_offending_value():
    issues = check(frame({"ITNO": ["ABCD"], "DESC": ["ok"]}), TARGET)

    too_long = only(issues, Kind.TOO_LONG)[0]
    assert (too_long.row, too_long.field, too_long.before) == (0, "ITNO", "ABCD")
    assert too_long.message == "exceeds len 3"


def test_spaces_and_duplicates_split_into_two_kinds():
    issues = check(frame({"ITNO": ["A B", "A B"], "DESC": ["ok", "ok"]}), TARGET)

    assert [it.row for it in only(issues, Kind.BAD_FORMAT)] == [0, 1]
    assert [it.row for it in only(issues, Kind.DUPLICATE_KEY)] == [0, 1]


def test_bad_code_reports_the_tenant_table():
    issues = check(frame({"ITNO": ["A"], "DESC": ["ok"], "CSCD": ["FR"]}), TARGET)

    bad = only(issues, Kind.BAD_CODE)[0]
    assert (bad.field, bad.before, bad.message) == ("CSCD", "FR", "not in CSCD")


def test_empty_code_cell_is_allowed():
    issues = check(frame({"ITNO": ["A"], "DESC": ["ok"], "CSCD": [""]}), TARGET)

    assert only(issues, Kind.BAD_CODE) == []


def test_only_declared_code_tables_are_checked():
    undeclared = make_target(code_tables=())

    issues = check(frame({"ITNO": ["A"], "DESC": ["ok"], "CSCD": ["FR"]}), undeclared)

    assert only(issues, Kind.BAD_CODE) == []


def test_email_validity_moved_here_from_score():
    df = frame({"ITNO": ["A", "B"], "DESC": ["ok", "ok"], "EMAIL": ["nope", "a@b.co"]})
    issues = check(df, TARGET)

    bad = only(issues, Kind.BAD_FORMAT)
    assert [(it.row, it.field) for it in bad] == [(0, "EMAIL")]


def test_placeholders_are_not_validated_as_emails():
    issues = check(frame({"ITNO": ["A"], "DESC": ["ok"], "EMAIL": ["N/A"]}), TARGET)

    assert only(issues, Kind.BAD_FORMAT) == []


def test_prepare_applies_only_the_targets_defaults():
    target = make_target(
        fields=[{"name": "STAT"}, {"name": "ORTY"}],
        code_tables=(),
        defaults_key="defaults_X",
        codes={"defaults_X": {"STAT": "20"}},
    )

    out = prepare(frame({"STAT": ["", "10"], "ORTY": ["", "P01"]}), target)

    assert out["STAT"].tolist() == ["20", "10"]
    assert out["ORTY"].tolist() == ["", "P01"]


def test_prepare_does_not_inject_mms_defaults_into_a_customer():
    customer = TARGETS.get("CRS610.json")

    out = prepare(frame({"STAT": [""], "YREF": ["LEGACY0001"]}), customer)

    assert out["STAT"].tolist() == [""]


def test_prepare_derives_alcu_from_yref_before_validation():
    customer = TARGETS.get("CRS610.json")
    df = frame({"CUNO": ["1"], "YREF": ["LEGACY0001X"], "ALCU": [""], "CUTM": ["ACME"], "CUNM": ["ACME"], "CUA1": ["Street"]})

    prepared = prepare(df, customer)

    assert prepared["ALCU"].tolist() == ["LEGACY0001"]
    assert df["ALCU"].tolist() == [""]
    assert only(check(prepared, customer), Kind.TOO_LONG) == []


def test_prepare_keeps_an_existing_alcu():
    customer = TARGETS.get("CRS610.json")
    df = frame({"YREF": ["LEGACY0001"], "ALCU": ["MANUAL"]})

    assert prepare(df, customer)["ALCU"].tolist() == ["MANUAL"]


def test_check_does_not_mutate_the_frame():
    df = frame({"ITNO": ["ABCD"], "DESC": [""]})
    snapshot = df.copy(deep=True)

    check(df, TARGET)

    pd.testing.assert_frame_equal(df, snapshot)


def test_required_orty_on_a_supplier_is_now_reported():
    """Documents the deliberate change: CRS620 no longer borrows a warehouse ORTY."""
    supplier = TARGETS.get("CRS620.json")
    prepared = prepare(frame({"CUNO": ["1"], "ORTY": [""], "CSCD": ["US"], "CUCD": ["USD"]}), supplier)

    assert Kind.MANDATORY_BLANK in [it.kind for it in check(prepared, supplier)]


def test_orphans_name_their_target_and_source_row():
    basic = frame({"ITNO": ["A"]})
    fac = frame({"FACI": ["100", "100"], "ITNO": ["A", "Z"]})

    issues = find_orphans(basic, fac, None, None)

    assert len(issues) == 1
    orphan = issues[0]
    assert (orphan.kind, orphan.target, orphan.stage) == (Kind.ORPHAN, "ItemFacility", "cross")
    assert (orphan.row, orphan.field, orphan.before) == (1, "ITNO", "Z")
    assert "FACI 100" in orphan.message


def test_warehouse_orphan_checks_the_composite_key():
    fac = frame({"FACI": ["100"], "ITNO": ["A"]})
    whs = frame({"FACI": ["100", "100"], "WHLO": ["101", "102"], "ITNO": ["A", "B"]})

    issues = find_orphans(None, fac, whs, None)

    assert [(it.target, it.row) for it in issues] == [("ItemWarehouse", 1)]


def test_bom_orphan_accepts_prno_or_pnno():
    basic = frame({"ITNO": ["A"]})
    bom = frame({"FACI": ["100"], "PRNO": ["A"]})

    assert len(find_orphans(basic, None, None, bom)) == 0

    orphan_bom = frame({"FACI": ["100"], "PNNO": ["Z"]})
    issues = find_orphans(basic, None, None, orphan_bom)
    assert [(it.target, it.field) for it in issues] == [("ProductStructureHead", "PNNO")]
