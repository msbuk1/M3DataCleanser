"""Pandas cleansing recipes used by the workbench sidecar.

The Rust domain owns the plan, step order, column choice, and validation. This
module executes the plan and reports per-step counts, changed-cell issues, and
an optional wide column trace. The legacy ``app/core/transforms.py`` remains the
parity oracle; the eight legacy operations here intentionally follow it.
"""
from __future__ import annotations

import json
import re
from pathlib import Path

import pandas as pd
import pyarrow as pa
import pyarrow.parquet as pq

SRC_ROW = "src_row"
RECIPE_VERSION = "copy-fix-2"
TABLE_OPS = {"drop_duplicates"}
LEGACY_OPS = {
    "trim",
    "change_case",
    "find_replace",
    "normalize_number",
    "normalize_date",
    "map_codes",
    "fill_defaults",
    "drop_duplicates",
}
NEW_OPS = {"truncate", "pattern", "fill", "lookup"}
ALL_OPS = LEGACY_OPS | NEW_OPS


def normalize_key(value: object) -> str:
    """Upper-case and strip everything except A-Z and 0-9."""
    return re.sub(r"[^A-Z0-9]", "", str(value).upper())


def lookup_value(table: dict | None, value: object) -> str | None:
    if not table:
        return None
    raw = str(value)
    lookup = table.get("_lookup")
    if lookup is None:
        lookup = {}
        for mapping in table.get("mappings", []):
            source = str(mapping.get("from", ""))
            target = str(mapping.get("to", ""))
            for key in {normalize_key(source), source.strip().upper()}:
                if key:
                    lookup[key] = target
        table["_lookup"] = lookup
    for key in (normalize_key(raw), raw.strip().upper()):
        if key in lookup:
            return lookup[key]
    return None


def _table_for(params: dict, tables: list[dict]) -> dict | None:
    table_id = str(params.get("table_id") or "")
    if table_id:
        for table in tables:
            if str(table.get("id")) == table_id:
                return table
        return None
    domain = str(params.get("domain") or params.get("code_table") or "")
    if domain:
        for table in tables:
            if str(table.get("domain") or "") == domain:
                return table
    return None


def _changed(
    step: dict,
    frame: pd.DataFrame,
    before: pd.Series,
    after: pd.Series,
) -> list[dict]:
    issues = []
    for position in range(len(before)):
        old = str(before.iloc[position])
        new = str(after.iloc[position])
        if old == new:
            continue
        issues.append(
            {
                "step_id": str(step.get("id", "")),
                "kind": "changed",
                "severity": "note",
                "stage": "recipe",
                "row": int(frame.iloc[position][SRC_ROW]),
                "field": str(step.get("column", "")),
                "before": old,
                "after": new,
                "message": str(step.get("op", "")),
            }
        )
    return issues


def _skipped(step: dict, message: str) -> dict:
    return {
        "step_id": str(step.get("id", "")),
        "kind": "skipped",
        "severity": "warn",
        "stage": "recipe",
        "row": None,
        "field": str(step.get("column") or ""),
        "before": None,
        "after": None,
        "message": message,
    }


def op_trim(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    before = frame[column].astype(str)
    after = before.copy()
    mode = str(params.get("mode", "both"))
    if mode in ("both", "leading"):
        after = after.str.lstrip()
    if mode in ("both", "trailing"):
        after = after.str.rstrip()
    if params.get("collapse_inner") or params.get("collapse"):
        after = after.str.replace(r"\s+", " ", regex=True)
    frame[column] = after
    return frame, []


def op_change_case(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    before = frame[column].astype(str)
    case = str(params.get("case", "upper"))
    if case == "upper":
        after = before.str.upper()
    elif case == "lower":
        after = before.str.lower()
    elif case == "title":
        after = before.str.title()
    else:
        after = before.copy()
    frame[column] = after
    return frame, []


def op_find_replace(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    find = str(params.get("find", ""))
    if find == "":
        return frame, []
    replace = str(params.get("replace", ""))
    regex = bool(params.get("regex", False))
    whole_cell = bool(params.get("whole_cell", params.get("wholeCell", False)))
    case_sensitive = bool(params.get("case_sensitive", params.get("caseSensitive", True)))
    before = frame[column].astype(str)
    if whole_cell:
        if regex:
            flags = "" if case_sensitive else "(?i)"
            mask = before.str.fullmatch(flags + find, na=False)
        else:
            mask = before == find if case_sensitive else before.str.upper() == find.upper()
        frame[column] = before.mask(mask, replace)
    else:
        frame[column] = before.str.replace(find, replace, regex=regex, case=case_sensitive)
    return frame, []


def _parse_number(value: object, output_type: str) -> str:
    original = value
    text = str(value).strip().replace(" ", "").replace("'", "")
    if text in ("", "nan", "None", "-", "N/A", "n/a"):
        return ""
    negative = False
    if text.startswith("(") and text.endswith(")"):
        negative, text = True, text[1:-1]
    text = re.sub(r"[$%]", "", text)
    if "," in text and "." in text:
        if text.rfind(",") > text.rfind("."):
            text = text.replace(".", "").replace(",", ".")
        else:
            text = text.replace(",", "")
    elif "," in text:
        text = text.replace(",", ".")
    try:
        number = float(text)
        if negative:
            number = -number
        if output_type == "int":
            return str(int(round(number)))
        return str(int(number)) if number.is_integer() else str(number)
    except Exception:
        return text


def op_normalize_number(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    before = frame[column].astype(str)
    output_type = str(params.get("output_type", "decimal"))
    frame[column] = pd.Series(
        [_parse_number(value, output_type) for value in before],
        index=frame.index,
        dtype="object",
    )
    return frame, []


def op_normalize_date(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    dayfirst = bool(params.get("dayfirst", False))

    def convert(value: object) -> str:
        text = str(value).strip()
        if text in ("", "nan", "None"):
            return ""
        if re.match(r"^\d{5}$", text):
            try:
                base = pd.Timestamp("1899-12-30")
                return (base + pd.Timedelta(days=int(text))).strftime("%Y%m%d")
            except Exception:
                pass
        try:
            import warnings

            with warnings.catch_warnings():
                warnings.simplefilter("ignore", UserWarning)
                parsed = pd.to_datetime(text, dayfirst=dayfirst, errors="coerce")
            if pd.isna(parsed):
                return text
            return parsed.strftime("%Y%m%d")
        except Exception:
            return text

    before = frame[column].astype(str)
    frame[column] = pd.Series([convert(value) for value in before], index=frame.index, dtype="object")
    return frame, []


def op_map_codes(
    frame: pd.DataFrame,
    column: str,
    params: dict,
    tables: list[dict],
) -> tuple[pd.DataFrame, list[dict], list[str]]:
    table = _table_for(params, tables)
    before = frame[column].astype(str)
    unmapped: list[str] = []
    after_values = []
    for value in before:
        mapped = lookup_value(table, value)
        if mapped is None:
            if str(value).strip():
                unmapped.append(str(value))
            after_values.append(str(value))
        else:
            after_values.append(mapped)
    frame[column] = pd.Series(after_values, index=frame.index, dtype="object")
    return frame, [], unmapped


def op_lookup(
    frame: pd.DataFrame,
    column: str,
    params: dict,
    tables: list[dict],
) -> tuple[pd.DataFrame, list[dict], list[str]]:
    table = _table_for(params, tables)
    before = frame[column].astype(str)
    policy = str(params.get("unmapped", "keep"))
    unmapped: list[str] = []
    after_values = []
    for value in before:
        mapped = lookup_value(table, value)
        if mapped is None:
            if str(value).strip():
                unmapped.append(str(value))
            after_values.append("" if policy == "blank" else str(value))
        else:
            after_values.append(mapped)
    frame[column] = pd.Series(after_values, index=frame.index, dtype="object")
    return frame, [], unmapped


def op_fill_defaults(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    before = frame[column].astype(str)
    fill_value = str(params.get("fill_value", params.get("value", "")))
    frame[column] = before.mask(before.str.strip() == "", fill_value)
    return frame, []


def op_fill(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    return op_fill_defaults(frame, column, params)


def op_truncate(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    limit = int(params.get("length", 40))
    before = frame[column].astype(str)
    frame[column] = before.str.slice(0, max(limit, 0))
    return frame, []


def op_pattern(frame: pd.DataFrame, column: str, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    before = frame[column].astype(str)
    style = str(params.get("format", "digits"))
    if style == "digits":
        frame[column] = before.str.replace(r"\D", "", regex=True)
        return frame, []

    def e164(value: str) -> str:
        trimmed = value.strip()
        if not trimmed:
            return ""
        plus = trimmed.startswith("+")
        digits = re.sub(r"\D", "", trimmed)
        if not digits:
            return trimmed
        if plus:
            return f"+{digits}"
        if len(digits) == 10:
            return f"+1{digits}"
        return f"+{digits}"

    frame[column] = pd.Series([e164(value) for value in before], index=frame.index, dtype="object")
    return frame, []


def op_drop_duplicates(frame: pd.DataFrame, step: dict, params: dict) -> tuple[pd.DataFrame, list[dict]]:
    subset = params.get("subset")
    if subset is not None:
        subset = [str(column) for column in subset]
    else:
        column = step.get("column")
        subset = [str(column)] if column else None
    if subset is None:
        subset = [column for column in frame.columns if column != SRC_ROW]
    keep = str(params.get("keep", "first"))
    before = len(frame)
    frame = frame.drop_duplicates(subset=subset, keep=keep).copy()
    issue = {
        "step_id": str(step.get("id", "")),
        "kind": "deduped",
        "severity": "note",
        "stage": "recipe",
        "row": None,
        "field": ",".join(subset) if subset else "all",
        "before": str(before),
        "after": str(len(frame)),
        "message": f"{before - len(frame)} duplicate row(s) dropped",
    }
    return frame, [issue]


def apply_step(
    frame: pd.DataFrame,
    step: dict,
    tables: list[dict],
) -> tuple[pd.DataFrame, list[dict], list[str]]:
    op = str(step.get("op", ""))
    params = dict(step.get("params") or {})
    column = step.get("column")
    if op not in ALL_OPS:
        return frame, [_skipped(step, f"unknown op '{op}'")], []
    if op in TABLE_OPS:
        try:
            return op_drop_duplicates(frame, step, params) + ([],)
        except Exception as error:
            return frame, [_skipped(step, f"bad params: {error}")], []
    if not column:
        return frame, [_skipped(step, "no column set")], []
    column = str(column)
    if column not in frame.columns:
        return frame, [_skipped(step, "column missing - skipped")], []
    if op in {"map_codes", "lookup"} and _table_for(params, tables) is None:
        return frame, [_skipped(step, "conversion table missing - skipped")], []

    before = frame[column].astype(str).copy()
    try:
        if op == "trim":
            frame, issues = op_trim(frame, column, params)
        elif op == "change_case":
            frame, issues = op_change_case(frame, column, params)
        elif op == "find_replace":
            frame, issues = op_find_replace(frame, column, params)
        elif op == "normalize_number":
            frame, issues = op_normalize_number(frame, column, params)
        elif op == "normalize_date":
            frame, issues = op_normalize_date(frame, column, params)
        elif op == "map_codes":
            frame, issues, unmapped = op_map_codes(frame, column, params, tables)
            return frame, _changed(step, frame, before, frame[column].astype(str)) + issues, unmapped
        elif op == "lookup":
            frame, issues, unmapped = op_lookup(frame, column, params, tables)
            return frame, _changed(step, frame, before, frame[column].astype(str)) + issues, unmapped
        elif op == "fill_defaults":
            frame, issues = op_fill_defaults(frame, column, params)
        elif op == "fill":
            frame, issues = op_fill(frame, column, params)
        elif op == "truncate":
            frame, issues = op_truncate(frame, column, params)
        elif op == "pattern":
            frame, issues = op_pattern(frame, column, params)
        else:
            return frame, [_skipped(step, f"unsupported op '{op}'")], []
    except Exception as error:
        return frame, [_skipped(step, f"bad params: {error}")], []

    after = frame[column].astype(str)
    return frame, _changed(step, frame, before, after) + issues, []


def _trace_stage(frame: pd.DataFrame, column: str, name: str) -> pd.DataFrame:
    return frame[[SRC_ROW, column]].rename(columns={column: name})


def run_plan(
    frame: pd.DataFrame,
    plan: dict,
    tables: list[dict] | None = None,
    trace_column: str | None = None,
) -> dict:
    """Execute a plan and return counts, issues, and optional trace frames."""
    tables = tables or []
    frame = frame.copy()
    if SRC_ROW not in frame.columns:
        raise ValueError("The source table has no src_row column")
    frame[SRC_ROW] = frame[SRC_ROW].astype("int64")
    rows_before = len(frame)

    issues: list[dict] = []
    summaries: list[dict] = []
    trace = None
    trace_stages: list[dict] = []
    if trace_column:
        trace_column = str(trace_column)
        if trace_column not in frame.columns:
            raise ValueError(f"Trace column not found: {trace_column}")
        trace = _trace_stage(frame, trace_column, "stage_0")
        trace_stages.append(
            {
                "index": 0,
                "label": "Raw",
                "step_id": None,
                "op": "raw",
                "column": trace_column,
                "changed": 0,
                "removed": 0,
                "rows": int(len(frame)),
            }
        )

    for step in plan.get("steps", []):
        step_id = str(step.get("id", ""))
        op = str(step.get("op", ""))
        column = step.get("column")
        if not step.get("enabled", True):
            summaries.append(
                {
                    "step_id": step_id,
                    "op": op,
                    "column": column,
                    "status": "disabled",
                    "rows_before": len(frame),
                    "rows_after": len(frame),
                    "changed": 0,
                    "removed": 0,
                    "skipped": 0,
                    "unmapped_count": 0,
                    "unmapped_values": [],
                    "over_length_values": [],
                    "message": "",
                }
            )
            continue

        before_rows = len(frame)
        before_trace = frame[[SRC_ROW, trace_column]].copy() if trace_column else None
        before_values = []
        if op in {"lookup", "map_codes"} and column and column in frame.columns:
            before_values = frame[column].astype(str).tolist()
        next_frame, found, unmapped = apply_step(frame, step, tables)
        removed = before_rows - len(next_frame) if op in TABLE_OPS else 0
        changed = sum(1 for issue in found if issue["kind"] == "changed")
        skipped = sum(1 for issue in found if issue["kind"] == "skipped")
        issues.extend(found)
        frame = next_frame

        column_label = str(column).upper() if column else ""
        trace_relevant = bool(trace_column) and (
            (op in TABLE_OPS and removed > 0)
            or (op not in TABLE_OPS and column_label == trace_column.upper())
        )

        if trace_relevant:
            stage_changed = 0
            stage_removed = 0
            if before_trace is not None:
                after_values = {
                    int(row[SRC_ROW]): str(row[trace_column])
                    for _, row in frame.iterrows()
                }
                for _, row in before_trace.iterrows():
                    src_row = int(row[SRC_ROW])
                    if src_row not in after_values:
                        stage_removed += 1
                    elif str(row[trace_column]) != after_values[src_row]:
                        stage_changed += 1
            if before_trace is not None and len(frame) < before_rows:
                # Keep the raw row set and null the removed rows at later stages.
                trace = trace.merge(
                    _trace_stage(frame, trace_column, f"stage_{len(trace_stages)}"),
                    on=SRC_ROW,
                    how="left",
                )
            else:
                trace = trace.merge(
                    _trace_stage(frame, trace_column, f"stage_{len(trace_stages)}"),
                    on=SRC_ROW,
                    how="outer",
                )
            trace_stages.append(
                {
                    "index": len(trace_stages),
                    "label": str(step.get("label") or op),
                    "step_id": step_id,
                    "op": op,
                    "column": trace_column,
                    "changed": stage_changed,
                    "removed": stage_removed,
                    "rows": int(len(frame)),
                }
            )

        over_length_values = []
        if op in {"lookup", "map_codes"} and before_values:
            table = _table_for(dict(step.get("params") or {}), tables)
            limit = table.get("target_length") if table else None
            if limit is not None:
                targets = {
                    target
                    for target in (lookup_value(table, value) for value in before_values)
                    if target is not None and len(target) > int(limit)
                }
                over_length_values = sorted(targets)

        summaries.append(
            {
                "step_id": step_id,
                "op": op,
                "column": column,
                "status": "skipped" if skipped and len(found) == skipped else "applied",
                "rows_before": before_rows,
                "rows_after": len(frame),
                "changed": changed,
                "removed": removed,
                "skipped": skipped,
                "unmapped_count": len(set(unmapped)),
                "unmapped_values": sorted(set(unmapped))[:50],
                "over_length_values": over_length_values,
                "message": found[0]["message"] if skipped else "",
            }
        )

    if trace is not None:
        trace = trace.sort_values(SRC_ROW).reset_index(drop=True)
        for column in trace.columns:
            if column != SRC_ROW:
                trace[column] = trace[column].fillna("").astype(str)
        trace[SRC_ROW] = trace[SRC_ROW].astype("int64")

    return {
        "recipe_version": RECIPE_VERSION,
        "rows_before": rows_before,
        "rows_after": len(frame),
        "changed": sum(summary["changed"] for summary in summaries),
        "removed": sum(summary["removed"] for summary in summaries),
        "skipped": sum(summary["skipped"] for summary in summaries),
        "unmapped": sum(summary["unmapped_count"] for summary in summaries),
        "blocking": any(summary.get("over_length_values") for summary in summaries),
        "steps": summaries,
        "issues": issues,
        "frame": frame,
        "trace": trace,
        "trace_stages": trace_stages,
    }


def write_issues(issues: list[dict], path: Path) -> None:
    columns = [
        "step_id",
        "kind",
        "severity",
        "stage",
        "row",
        "field",
        "before",
        "after",
        "message",
    ]
    table = pa.table(
        {
            column: pa.array(
                [issue.get(column) for issue in issues],
                type=pa.int64() if column == "row" else pa.string(),
            )
            for column in columns
        }
    )
    pq.write_table(table, path)


def write_trace(trace: pd.DataFrame, path: Path) -> None:
    table = pa.Table.from_pandas(trace, preserve_index=False)
    pq.write_table(table, path)


def write_table(frame: pd.DataFrame, path: Path) -> None:
    table = pa.Table.from_pandas(frame, preserve_index=False)
    pq.write_table(table, path)


def write_trace_meta(meta: dict, path: Path) -> None:
    path.write_text(json.dumps(meta, ensure_ascii=False, indent=2), encoding="utf-8")
