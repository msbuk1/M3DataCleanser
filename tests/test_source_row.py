import pandas as pd

from app.core.io import SRC_ROW
from app.core.transforms import op_change_case, op_drop_duplicates, op_trim


def frame(values, index=(0, 1, 2, 3)):
    return pd.DataFrame({"ITNO": values}, index=pd.Index(list(index), name=SRC_ROW))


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
    assert list(issues["row"]) == [10, 11, 13]
