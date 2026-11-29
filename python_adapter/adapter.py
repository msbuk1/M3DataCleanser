"""Narrow Python adapter for the M3 Migration Workbench.

Protocol: one UTF-8 JSON request per stdin line, one UTF-8 JSON response per
stdout line. Diagnostics go to stderr. The adapter owns file reading,
pandas recipes, and Excel writing; Rust owns the project and domain rules.
"""
from __future__ import annotations

import codecs
import csv
import json
import sys
from pathlib import Path

import pandas as pd

try:
    from .export import export_validation
    from .recipes import run_plan, write_issues, write_table, write_trace
except ImportError:  # PyInstaller and direct script execution
    from export import export_validation
    from recipes import run_plan, write_issues, write_table, write_trace

CSV_ENCODINGS = ("utf-8-sig", "cp1252", "latin-1")
CSV_DELIMITERS = (",", ";", "\t", "|")
CSV_SAMPLE_BYTES = 64 * 1024
SRC_ROW = "src_row"


def unique_columns(columns: list[object], reserved: tuple[str, ...] = ()) -> list[str]:
    """Uppercase and disambiguate source headers without losing duplicates.

    Suffixes skip names that already occur in the source, so ``NAME, NAME,
    NAME__1`` becomes ``NAME, NAME__2, NAME__1`` instead of producing a
    duplicate label. Reserved names such as ``src_row`` are always suffixed.
    """
    names = [
        (str(column) if column is not None else "").strip().upper() or "UNNAMED"
        for column in columns
    ]
    reserved_names = set(reserved)
    source_names = set(names)
    used: set[str] = set()
    counters: dict[str, int] = {}
    out: list[str] = []

    for base in names:
        if base in reserved_names or base in used:
            counter = counters.get(base, 0)
            while True:
                counter += 1
                candidate = f"{base}__{counter}"
                if candidate in used or candidate in reserved_names:
                    continue
                if candidate in source_names and candidate != base:
                    continue
                break
            counters[base] = counter
        else:
            candidate = base
        used.add(candidate)
        out.append(candidate)
    return out


def _decode_sample(source: Path, encoding: str) -> str:
    """Decode a prefix without failing on a multi-byte character at the edge."""
    with source.open("rb") as handle:
        data = handle.read(CSV_SAMPLE_BYTES)
    decoder = codecs.getincrementaldecoder(encoding)(errors="strict")
    return decoder.decode(data, final=False)


def _sniff_delimiter(sample: str) -> str | None:
    try:
        return csv.Sniffer().sniff(sample, delimiters=",;\t|").delimiter
    except csv.Error:
        return None


def _read_csv_with(source: Path, encoding: str, delimiter: str) -> pd.DataFrame:
    return pd.read_csv(
        source,
        header=None,
        dtype=str,
        keep_default_na=False,
        encoding=encoding,
        sep=delimiter,
        skip_blank_lines=False,
    )


def _read_csv(source: Path) -> tuple[pd.DataFrame, str, str]:
    """Try the legacy encodings and delimiters, preferring the sniffed one.

    ``header=None`` is deliberate: pandas otherwise renames duplicate headers
    (``A``, ``A.1``) before the workbench can disambiguate them itself. The
    first row is turned into the header by :func:`normalize_frame`.
    """
    last_error: Exception | None = None
    best: tuple[int, pd.DataFrame, str, str] | None = None

    for encoding in CSV_ENCODINGS:
        try:
            sample = _decode_sample(source, encoding)
        except UnicodeDecodeError as error:
            last_error = error
            continue

        sniffed = _sniff_delimiter(sample)
        candidates = [sniffed] if sniffed else []
        candidates.extend(
            candidate for candidate in CSV_DELIMITERS if candidate not in candidates
        )
        for candidate in candidates:
            try:
                frame = _read_csv_with(source, encoding, candidate)
            except (pd.errors.ParserError, UnicodeDecodeError, ValueError) as error:
                last_error = error
                continue

            columns = frame.shape[1]
            if columns > 1 and candidate == sniffed:
                return frame, encoding, candidate
            if best is None or columns > best[0]:
                best = (columns, frame, encoding, candidate)

        if best is not None and best[0] > 1:
            return best[1], best[2], best[3]

    if best is not None:
        return best[1], best[2], best[3]

    raise ValueError(f"Could not read CSV: {last_error}")


def _read_xlsx(source: Path) -> tuple[pd.DataFrame, str]:
    with pd.ExcelFile(source, engine="openpyxl") as workbook:
        sheet = workbook.sheet_names[0]
        frame = pd.read_excel(
            workbook,
            sheet_name=sheet,
            header=None,
            dtype=str,
            keep_default_na=False,
            engine="openpyxl",
        )
    return frame, sheet


def _cell(value: object) -> str:
    if value is None:
        return ""
    try:
        if pd.isna(value):
            return ""
    except (TypeError, ValueError):
        pass
    return str(value)


def normalize_frame(frame: pd.DataFrame) -> tuple[pd.DataFrame, int]:
    """Turn the first row into headers, keep raw values, and add ``src_row``.

    Returns the canonical frame plus the number of data rows before fully empty
    rows are dropped. ``src_row`` is the zero-based position among those data
    rows, so gaps stay visible and are never renumbered.
    """
    if frame.empty or frame.shape[1] == 0:
        raise ValueError("The source has no header row")

    header = frame.iloc[0].tolist()
    data = frame.iloc[1:].reset_index(drop=True)
    data.columns = unique_columns(header, reserved=(SRC_ROW.upper(),))
    data = data.map(_cell)

    raw_row_count = len(data)
    data.insert(0, SRC_ROW, range(raw_row_count))

    content = data.drop(columns=[SRC_ROW])
    if content.shape[1] == 0:
        raise ValueError("The source has no data columns")

    keep_rows = content.apply(lambda column: column.str.strip().ne("")).any(axis=1)
    data = data.loc[keep_rows].reset_index(drop=True)
    data[SRC_ROW] = data[SRC_ROW].astype("int64")
    return data, raw_row_count


def read_table(path: str, output_path: str) -> dict:
    source = Path(path)
    if not source.is_file():
        raise FileNotFoundError(f"Source file not found: {source}")
    if source.stat().st_size == 0:
        raise ValueError("The source has no header row")

    suffix = source.suffix.lower()
    if suffix == ".csv":
        frame, encoding, delimiter = _read_csv(source)
        source_type = "csv"
        sheet = None
    elif suffix in {".xlsx", ".xlsm"}:
        frame, sheet = _read_xlsx(source)
        encoding = None
        delimiter = None
        source_type = "xlsx"
    else:
        raise ValueError("Supported source files are .csv, .xlsx, and .xlsm")

    frame, raw_row_count = normalize_frame(frame)

    destination = Path(output_path)
    destination.parent.mkdir(parents=True, exist_ok=True)
    write_table(frame, destination)
    return {
        "table_path": str(destination),
        "row_count": len(frame),
        "raw_row_count": raw_row_count,
        "column_count": max(len(frame.columns) - 1, 0),
        "columns": list(frame.columns),
        "source_type": source_type,
        "encoding": encoding,
        "delimiter": delimiter,
        "sheet": sheet,
    }


def apply_plan(path: str, output_path: str, payload: dict) -> dict:
    source = Path(path)
    if not source.is_file():
        raise FileNotFoundError(f"Source table not found: {source}")

    plan = payload.get("plan") or {}
    tables = payload.get("tables") or []
    trace_column = payload.get("trace_column")
    trace_path = payload.get("trace_path")
    issues_path = payload.get("issues_path")

    frame = pd.read_parquet(source)
    result = run_plan(frame, plan, tables=tables, trace_column=trace_column)
    cleaned = result.pop("frame")
    trace = result.pop("trace")
    issues = result.pop("issues")
    trace_stages = result.pop("trace_stages")
    stages = result.get("steps", [])

    cleaned = cleaned[["src_row", *[column for column in cleaned.columns if column != "src_row"]]]
    destination = Path(output_path)
    destination.parent.mkdir(parents=True, exist_ok=True)
    write_table(cleaned, destination)

    if issues_path:
        issues_destination = Path(issues_path)
        issues_destination.parent.mkdir(parents=True, exist_ok=True)
        write_issues(issues, issues_destination)

    if trace is not None:
        trace_destination = Path(trace_path) if trace_path else None
        if trace_destination is None:
            raise ValueError("trace_path is required when trace_column is set")
        trace_destination.parent.mkdir(parents=True, exist_ok=True)
        write_trace(trace, trace_destination)

    return {
        "table_path": str(destination),
        "recipe_version": result.get("recipe_version"),
        "rows_before": result["rows_before"],
        "rows_after": result["rows_after"],
        "changed": result["changed"],
        "removed": result["removed"],
        "skipped": result["skipped"],
        "unmapped": result["unmapped"],
        "blocking": result["blocking"],
        "steps": stages,
        "trace_path": str(trace_path) if trace is not None and trace_path else None,
        "trace_stages": trace_stages,
    }


def handle(request: dict) -> dict:
    request_id = str(request.get("id", ""))
    try:
        operation = request.get("op")
        if operation == "ping":
            return {"id": request_id, "ok": True, "result": {"ready": True}}
        if operation == "read_table":
            result = read_table(str(request["path"]), str(request["output_path"]))
            return {"id": request_id, "ok": True, "result": result}
        if operation == "apply_plan":
            result = apply_plan(
                str(request["path"]),
                str(request["output_path"]),
                request.get("payload") or {},
            )
            return {"id": request_id, "ok": True, "result": result}
        if operation == "export_validation":
            result = export_validation(request.get("payload") or {})
            return {"id": request_id, "ok": True, "result": result}
        raise ValueError(f"unsupported operation: {operation}")
    except Exception as error:
        return {"id": request_id, "ok": False, "error": str(error)}


def main() -> None:
    sys.stdin.reconfigure(encoding="utf-8")
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    for line in sys.stdin:
        if not line.strip():
            continue
        try:
            request = json.loads(line)
        except json.JSONDecodeError as error:
            response = {"id": "", "ok": False, "error": f"invalid JSON: {error}"}
        else:
            response = handle(request)
        print(json.dumps(response, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
