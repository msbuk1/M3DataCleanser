import dataclasses

import pytest

from app.core.issues import FULL_COLUMNS, LEGACY_COLUMNS, Issue, Issues, Kind, Severity


def test_severity_follows_kind():
    assert Issue(Kind.MANDATORY_BLANK).severity is Severity.ERROR
    assert Issue(Kind.SKIPPED).severity is Severity.WARN
    assert Issue(Kind.CHANGED).severity is Severity.NOTE
    assert Issue(Kind.DEDUPED).severity is Severity.NOTE


def test_severity_can_be_overridden_and_strings_coerce():
    assert Issue(Kind.TOO_LONG, severity="warn").severity is Severity.WARN
    assert Issue("orphan").kind is Kind.ORPHAN


def test_unknown_kind_fails_fast():
    with pytest.raises(ValueError):
        Issue("typo")


def test_issue_is_frozen():
    issue = Issue(Kind.CHANGED, before=" a ", after="a")
    with pytest.raises(dataclasses.FrozenInstanceError):
        issue.before = "b"


def test_value_prefers_before_and_falls_back_to_after():
    assert Issue(Kind.TOO_LONG, before="TOOLONG").value == "TOOLONG"
    assert Issue(Kind.CHANGED, after="fixed").value == "fixed"
    assert Issue(Kind.MISSING_COLUMN).value == ""


@pytest.mark.parametrize(
    "kind,before,message",
    [
        (Kind.MISSING_COLUMN, None, "missing required column"),
        (Kind.MANDATORY_BLANK, "", "mandatory blank"),
    ],
)
def test_legacy_projection_keeps_four_columns_then_appends(kind, before, message):
    row = Issue(kind, field="CUNO", row=3, before=before, message=message).legacy()
    assert list(row) == LEGACY_COLUMNS
    assert (row["row"], row["field"], row["issue"]) == (3, "CUNO", message)


def test_legacy_row_is_blank_for_column_level_records():
    assert Issue(Kind.MISSING_COLUMN, field="CUTM").legacy()["row"] == ""


def test_collector_merges_and_counts():
    a = Issues()
    a.add(Kind.TOO_LONG, field="CUNM", row=1, before="x")
    a.add(Kind.CHANGED, field="CUNM", row=1, stage="recipe", before="x", after="X")
    b = Issues()
    b.add(Kind.SKIPPED, field="EMAIL", stage="recipe", message="column missing")

    a.extend(b)

    assert len(a) == 3
    assert a.count(severity=Severity.ERROR) == 1
    assert a.count(kind=Kind.SKIPPED) == 1
    assert a.count(stage="recipe") == 2
    assert a.summary() == {"error": 1, "warn": 1, "note": 1, "total": 3}


def test_error_cells_are_distinct_pairs_not_records():
    issues = Issues()
    row = 7
    issues.add(Kind.MANDATORY_BLANK, field="CUNM", row=row)
    issues.add(Kind.TOO_LONG, field="CUNM", row=row, before="x" * 40)
    issues.add(Kind.MISSING_COLUMN, field="CUTM")  # column level: not a cell
    issues.add(Kind.TOO_LONG, field="CUNM", row=9, before="y" * 40)
    issues.add(Kind.CHANGED, field="CUNM", row=11, stage="recipe", before=" z ", after="z")

    assert issues.error_cells() == {(7, "CUNM"), (9, "CUNM")}


def test_frames_have_stable_columns_even_when_empty():
    empty = Issues()
    assert list(empty.frame().columns) == FULL_COLUMNS
    assert list(empty.frame(legacy=True).columns) == LEGACY_COLUMNS

    full = Issues()
    full.add(Kind.BAD_CODE, field="CSCD", row=2, target="Customer", before="FR", message="not in CSCD")
    frame = full.frame()
    assert list(frame.columns) == FULL_COLUMNS
    assert frame.loc[0, "target"] == "Customer"
    assert frame.loc[0, "severity"] == "error"
