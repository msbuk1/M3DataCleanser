import pandas as pd

from app.core.codes import Codes
from app.core.io import SRC_ROW
from app.core.issues import Kind
from app.core.transforms import (
    REGISTRY,
    apply_recipe,
    op_change_case,
    op_drop_duplicates,
    op_map_codes,
    op_trim,
)


def frame(values, index=None):
    labels = list(range(len(values))) if index is None else list(index)
    return pd.DataFrame({"ITNO": values}, index=pd.Index(labels, name=SRC_ROW))


def test_ops_preserve_the_source_row_identity():
    df = frame([" a", "b", "c", "d"])
    out, _ = op_trim(df, "ITNO")
    assert list(out.index) == [0, 1, 2, 3]
    assert out.index.name == SRC_ROW


def test_drop_duplicates_keeps_source_rows_instead_of_renumbering():
    df = frame(["A", "B", "A", "C"], index=(10, 11, 12, 13))

    out, _ = op_drop_duplicates(df, subset=["ITNO"])

    assert out["ITNO"].tolist() == ["A", "B", "C"]
    assert list(out.index) == [10, 11, 13]
    assert out.index.name == SRC_ROW


def test_ops_still_align_after_a_dedupe():
    df = frame(["A", "B", "A", "C"], index=(10, 11, 12, 13))
    deduped, _ = op_drop_duplicates(df, subset=["ITNO"])

    out, issues = op_change_case(deduped, "ITNO", case="lower")

    assert list(out.index) == [10, 11, 13]
    assert [it.row for it in issues] == [10, 11, 13]


def test_trim_reports_a_note_with_both_values():
    out, issues = op_trim(frame([" a ", "b"]), "ITNO")

    assert out["ITNO"].tolist() == ["a", "b"]
    assert len(issues) == 1
    note = issues[0]
    assert (note.kind, note.severity.value, note.row) == (Kind.CHANGED, "note", 0)
    assert (note.before, note.after) == (" a ", "a")


def test_map_codes_translates_meaning_with_the_given_vocabulary():
    codes = Codes.from_tables({"aliases": {"country": {"FR": ["FRANCE"]}}})

    out, issues = op_map_codes(frame(["FRANCE", "Atlantis"]), "ITNO", domain="country", codes=codes)

    assert out["ITNO"].tolist() == ["FR", "Atlantis"]  # unknown values stay untouched
    assert [(it.before, it.after) for it in issues] == [("FRANCE", "FR")]


def test_apply_recipe_injects_the_vocabulary_for_map_codes():
    codes = Codes.from_tables({"aliases": {"country": {"SE": ["SWEDEN"]}}})

    out, _ = apply_recipe(
        frame(["SWEDEN"]),
        [{"op": "map_codes", "column": "ITNO", "params": {"domain": "country"}}],
        codes=codes,
    )

    assert out["ITNO"].tolist() == ["SE"]


def test_dedupe_reports_row_counts_as_a_note():
    _, issues = op_drop_duplicates(frame(["A", "A", "B"]), subset=["ITNO"])

    note = issues[0]
    assert note.kind is Kind.DEDUPED
    assert (note.before, note.after) == ("3", "2")
    assert note.row is None


def test_apply_recipe_skips_bad_steps_instead_of_raising():
    out, issues = apply_recipe(
        frame(["A", "B"]),
        [
            {"op": "no_such_op", "column": "ITNO"},
            {"op": "trim", "column": "MISSING"},
            {"op": "trim", "column": "ITNO", "params": {"nope": 1}},
            {"op": "change_case", "column": None, "params": {}},
        ],
    )

    assert out["ITNO"].tolist() == ["A", "B"]
    assert issues.count(kind=Kind.SKIPPED) == 4
    assert all(it.severity.value == "warn" for it in issues)


def test_apply_recipe_uses_table_op_signature():
    out, issues = apply_recipe(
        frame(["A", "A", "B"]),
        [{"op": "drop_duplicates", "params": {"subset": ["ITNO"]}}],
    )

    assert out["ITNO"].tolist() == ["A", "B"]
    assert issues.count(kind=Kind.DEDUPED) == 1


def test_every_registry_entry_is_an_op():
    assert set(REGISTRY) == {
        "trim",
        "change_case",
        "find_replace",
        "normalize_number",
        "normalize_date",
        "map_codes",
        "fill_defaults",
        "drop_duplicates",
    }
