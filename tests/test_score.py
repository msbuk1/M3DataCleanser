import pandas as pd

from app.core.codes import Codes
from app.core.io import SRC_ROW
from app.core.issues import Issues, Kind
from app.core.score import cleanliness_score


def frame():
    return pd.DataFrame(
        {"ITNO": ["A", "B"], "DESC": ["x", "y"]},
        index=pd.Index([0, 1], name=SRC_ROW),
    )


def test_clean_frame_scores_100():
    score = cleanliness_score(frame())
    assert score["score"] == 100.0
    assert score["bad_cells"] == 0


def test_change_notes_do_not_lower_the_score():
    """The regression: a successful trim used to count as a defect."""
    base = cleanliness_score(frame())

    changed = Issues()
    changed.add(Kind.CHANGED, field="DESC", row=0, stage="recipe", before=" x ", after="x")

    assert cleanliness_score(frame(), changed)["score"] == base["score"]
    assert cleanliness_score(frame(), changed)["details"]["mi_errors"] == 0


def test_an_error_issue_lowers_the_score():
    issues = Issues()
    issues.add(Kind.TOO_LONG, field="DESC", row=0, before="xxxxxxx")

    score = cleanliness_score(frame(), issues)

    assert score["score"] < 100
    assert score["details"]["mi_errors"] == 1


def test_two_errors_on_one_cell_count_once():
    one = Issues()
    one.add(Kind.TOO_LONG, field="DESC", row=0)
    two = Issues()
    two.add(Kind.TOO_LONG, field="DESC", row=0)
    two.add(Kind.MANDATORY_BLANK, field="DESC", row=0)

    assert one.error_cells() == two.error_cells()
    assert cleanliness_score(frame(), one)["score"] == cleanliness_score(frame(), two)["score"]


def test_column_level_errors_do_not_consume_cell_budget():
    issues = Issues()
    issues.add(Kind.MISSING_COLUMN, field="CUTM")

    score = cleanliness_score(frame(), issues)

    assert score["score"] == 100.0
    assert score["details"]["schema_errors"] == 1
    assert score["details"]["mi_errors"] == 0


def test_invalid_email_is_reported_separately():
    issues = Issues()
    issues.add(Kind.BAD_FORMAT, field="EMAIL", row=0, before="nope")

    details = cleanliness_score(frame(), issues)["details"]

    assert details["invalid_email"] == 1
    assert details["mi_errors"] == 1


def test_alias_spellings_of_the_same_country_are_inconsistent():
    df = pd.DataFrame({"COUNTRY": ["USA", "US"]}, index=pd.Index([0, 1], name=SRC_ROW))
    codes = Codes.from_tables({"aliases": {"country": {"US": ["USA"]}}})

    score = cleanliness_score(df, codes=codes)

    assert score["details"]["inconsistent"] == 2


def test_without_the_vocabulary_two_spellings_are_not_grouped():
    df = pd.DataFrame({"COUNTRY": ["USA", "US"]}, index=pd.Index([0, 1], name=SRC_ROW))

    score = cleanliness_score(df, codes=Codes.from_tables({}))

    assert score["details"]["inconsistent"] == 0

