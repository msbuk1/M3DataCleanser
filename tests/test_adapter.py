import datetime
from pathlib import Path

import openpyxl
import pandas as pd
import pytest

from python_adapter.adapter import _decode_sample, read_table, unique_columns


def read_back(source: Path, destination: Path) -> tuple[pd.DataFrame, dict]:
    result = read_table(str(source), str(destination))
    return pd.read_parquet(destination), result


def test_csv_cp1252_semicolon_preserves_text_and_leading_zeros(tmp_path: Path):
    source = tmp_path / "legacy.csv"
    source.write_bytes("KUNDNR;NAMN\n001;Åsa\n002;Björn\n".encode("cp1252"))
    frame, result = read_back(source, tmp_path / "table.parquet")

    assert frame.columns.tolist() == ["src_row", "KUNDNR", "NAMN"]
    assert frame["src_row"].tolist() == [0, 1]
    assert frame["KUNDNR"].tolist() == ["001", "002"]
    assert frame["NAMN"].tolist() == ["Åsa", "Björn"]
    assert result["source_type"] == "csv"
    assert result["delimiter"] == ";"
    assert result["raw_row_count"] == 2
    assert result["column_count"] == 2


def test_duplicate_headers_and_empty_rows_keep_src_row_gaps(tmp_path: Path):
    source = tmp_path / "duplicates.csv"
    source.write_text(
        "A,A,B\n1,2,x\n3,4,y\n,,\n5,6,z\n",
        encoding="utf-8",
    )
    frame, result = read_back(source, tmp_path / "table.parquet")

    assert frame.columns.tolist() == ["src_row", "A", "A__1", "B"]
    assert frame["src_row"].tolist() == [0, 1, 3]
    assert frame["A"].tolist() == ["1", "3", "5"]
    assert result["raw_row_count"] == 4
    assert result["row_count"] == 3


def test_tab_delimiter_survives_commas_inside_values(tmp_path: Path):
    source = tmp_path / "tabbed.csv"
    source.write_text("CODE\tNAME\n001\tAcme, Inc.\n002\tBeta, Ltd.\n", encoding="utf-8")
    frame, result = read_back(source, tmp_path / "table.parquet")

    assert result["delimiter"] == "\t"
    assert frame.columns.tolist() == ["src_row", "CODE", "NAME"]
    assert frame["NAME"].tolist() == ["Acme, Inc.", "Beta, Ltd."]


def test_raw_whitespace_is_not_trimmed(tmp_path: Path):
    source = tmp_path / "whitespace.csv"
    source.write_text('NAME,DESC\n  Acme  ,"  hello  "\n', encoding="utf-8")
    frame, _ = read_back(source, tmp_path / "table.parquet")

    assert frame["NAME"].tolist() == ["  Acme  "]
    assert frame["DESC"].tolist() == ["  hello  "]


def test_all_empty_columns_are_kept_for_the_raw_profile(tmp_path: Path):
    source = tmp_path / "empty-column.csv"
    source.write_text("A,B,C\n1,,x\n2,,y\n", encoding="utf-8")
    frame, result = read_back(source, tmp_path / "table.parquet")

    assert frame.columns.tolist() == ["src_row", "A", "B", "C"]
    assert frame["B"].tolist() == ["", ""]
    assert result["column_count"] == 3


def test_suffixes_skip_names_that_already_exist_in_the_source():
    assert unique_columns(["Name", "Name", "NAME__1"]) == ["NAME", "NAME__2", "NAME__1"]
    assert unique_columns(
        ["src_row", "src_row", "SRC_ROW__1", "VALUE"],
        reserved=("SRC_ROW",),
    ) == ["SRC_ROW__2", "SRC_ROW__3", "SRC_ROW__1", "VALUE"]


def test_reserved_src_row_header_is_renamed(tmp_path: Path):
    source = tmp_path / "reserved.csv"
    source.write_text("src_row,VALUE\n7,first\n8,second\n", encoding="utf-8")
    frame, _ = read_back(source, tmp_path / "table.parquet")

    assert frame.columns.tolist() == ["src_row", "SRC_ROW__1", "VALUE"]
    assert frame["src_row"].tolist() == [0, 1]
    assert frame["SRC_ROW__1"].tolist() == ["7", "8"]


def test_header_only_source_is_valid_and_empty(tmp_path: Path):
    source = tmp_path / "header-only.csv"
    source.write_text("ITNO,DESC\n", encoding="utf-8")
    frame, result = read_back(source, tmp_path / "table.parquet")

    assert frame.columns.tolist() == ["src_row", "ITNO", "DESC"]
    assert len(frame) == 0
    assert result["raw_row_count"] == 0


def test_xlsx_first_sheet_preserves_text_dates_and_decimals(tmp_path: Path):
    source = tmp_path / "legacy.xlsx"
    workbook = openpyxl.Workbook()
    sheet = workbook.active
    sheet.title = "Items"
    sheet.append(["KUNDNR", "NAMN", "DATUM", "BELOPP", "FORMEL"])
    sheet.append(["001", "Åsa", datetime.datetime(2024, 1, 2), 123.45, "=1+1"])
    sheet.append(["002", "Björn", datetime.datetime(2024, 1, 2, 13, 30), 0.1, "=SUM(A2:A3)"])
    workbook.save(source)

    frame, result = read_back(source, tmp_path / "table.parquet")

    assert frame.columns.tolist() == ["src_row", "KUNDNR", "NAMN", "DATUM", "BELOPP", "FORMEL"]
    assert frame["src_row"].tolist() == [0, 1]
    assert frame["KUNDNR"].tolist() == ["001", "002"]
    assert frame["NAMN"].tolist() == ["Åsa", "Björn"]
    assert frame["DATUM"].tolist() == ["2024-01-02 00:00:00", "2024-01-02 13:30:00"]
    assert frame["BELOPP"].tolist() == ["123.45", "0.1"]
    assert frame["FORMEL"].tolist() == ["", ""]
    assert result["source_type"] == "xlsx"
    assert result["sheet"] == "Items"


def test_unsupported_extension_is_rejected(tmp_path: Path):
    source = tmp_path / "legacy.txt"
    source.write_text("A\n1\n", encoding="utf-8")

    with pytest.raises(ValueError, match="Supported source files"):
        read_table(str(source), str(tmp_path / "table.parquet"))


def test_source_without_a_header_row_is_rejected(tmp_path: Path):
    source = tmp_path / "empty.csv"
    source.write_text("", encoding="utf-8")

    with pytest.raises(ValueError, match="no header row"):
        read_table(str(source), str(tmp_path / "table.parquet"))


def test_sample_decoder_tolerates_a_split_multibyte_character(tmp_path: Path):
    source = tmp_path / "split.csv"
    source.write_bytes(b"A\n" + b"x" * (64 * 1024 - 1) + "é".encode("utf-8"))

    sample = _decode_sample(source, "utf-8-sig")

    assert sample.startswith("A\n")
    assert "\ufffd" not in sample
