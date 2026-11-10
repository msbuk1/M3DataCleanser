import pandas as pd

from app.core.profile import profile_df


def test_profile_counts_placeholders_as_missing():
    df = pd.DataFrame({"A": ["", "N/A", "x"], "B": ["-", "y", "z"]})

    profile = profile_df(df).set_index("legacy_column")

    assert profile.loc["A", "missing"] == 2
    assert profile.loc["A", "missing_%"] == 66.7
    assert profile.loc["B", "missing"] == 1


def test_profile_still_counts_blanks_and_reports_shape():
    df = pd.DataFrame({"A": ["", "x", "x"]})

    row = profile_df(df).iloc[0]

    assert (row["rows"], row["missing"], row["unique"], row["dups"]) == (3, 1, 2, 1)
