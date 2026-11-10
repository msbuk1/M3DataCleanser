import pathlib

import pytest

from app.core.io import SRC_ROW, load_table

FIXTURES = pathlib.Path(__file__).resolve().parent / "fixtures"


def test_loads_cp1252_semicolon_file_and_names_the_source_row():
    df = load_table(str(FIXTURES / "legacy_customers_cp1252.csv"))

    assert list(df.columns) == ["CUSTNO", "NAME", "COUNTRY"]
    assert df.index.name == SRC_ROW
    assert list(df.index) == [0, 1]
    assert df["NAME"].tolist() == ["André", "Beta"]
    assert df["CUSTNO"].tolist() == ["001", "002"]  # leading zeros preserved


def test_drops_all_empty_rows_without_renumbering(tmp_path):
    p = tmp_path / "gaps.csv"
    p.write_text("ITNO,DESC\nA,one\n,\nB,three\n", encoding="utf-8")

    df = load_table(str(p))

    assert df["ITNO"].tolist() == ["A", "B"]
    assert list(df.index) == [0, 2]  # the gap is informative: row 2 is the third data row
    assert df.index.name == SRC_ROW


def test_duplicate_headers_never_produce_duplicate_labels(tmp_path):
    p = tmp_path / "dupes.csv"
    p.write_text("Name,Name\nfirst,second\n", encoding="utf-8")

    df = load_table(str(p))

    assert len(set(df.columns)) == len(df.columns) == 2
    assert df.columns[0] == "NAME"


def test_unique_disambiguates_and_uppercases():
    from app.core.io import _unique

    assert _unique(["Name", "Name", " name ", None]) == ["NAME", "NAME__1", "NAME__2", "UNNAMED"]
